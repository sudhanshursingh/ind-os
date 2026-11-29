//! Ind OS UX-01 System Shell — Consumer OS Composition & Visual Language
//!
//! Preserves exact interaction model (pointer capture, drag cancel, LIFO nav stack, K58 focus,
//! directional edge/bar swipes, dirty-rect partial redraws, and hardware truthfulness) while
//! elevating all 8 screens to a clean, calm, consumer-grade mobile OS visual standard.

use crate::ui::a11y::{
    build_semantic_tree, next_zoom_preset, MagnifierViewport, SemanticTree, SwitchScannerState,
};
use crate::ui::app_runtime::{
    AppLifecycleState, AppRuntimeEngine, AppSlot, WhyEvent, APP_ALL_CAPS, CAP_APP_NOTES_WRITE,
    MAX_APPS, MAX_WHY_EVENTS,
};
use crate::ui::calculator::{CalcKey, CalcTab, CalculatorState};
use crate::ui::calendar::{
    format_civil_date, format_local_hm, month_grid_info, CalEditorField, CalView, CalendarEvent,
    CalendarState, CivilDate, MAX_CAL_EVENTS,
};
use crate::ui::clock::{
    format_date_and_tz, format_stopwatch_ms, format_time_hhmm, format_time_hhmmss,
    format_weekday_date, ClockAppState, ClockTab, DateTime, TimezoneId, WallClockSource,
};
use crate::ui::contacts::{
    ContactField, ContactGroup, ContactsState, ContactsView, MAX_CONTACTS,
};
use crate::ui::connectivity::{
    format_mac_colon, BtConfigState, WifiConfigState, WifiEditorField, WifiView,
};
use crate::ui::components::{
    draw_elevated_card, draw_line_segment, draw_mono_string, draw_navigation_bar,
    draw_pill_badge, draw_pill_button, draw_pointer_reticle, draw_rounded_ring, draw_status_bar,
    draw_string_aa, draw_string_centered_aa, fill_rounded_rect, fixed_ascii_str,
    format_bytes_hex_buf, format_deci_c_buf, format_hex32_buf, format_hex64_buf, format_u64_buf,
    ButtonRole, PixelSurface,
};
use crate::ui::font::{
    draw_app_icon, draw_hero_clock, draw_hero_digits, draw_icon, measure_str_px, AppIconKind,
    IconKind,
};
use crate::ui::notifications::{
    AisSafetyMode, ConsentReceiptEntry, NotifPriority, NotificationEntry, NotificationManager,
    ShadeViewTab, CAP_NOTIFY_POST, CAP_QUICK_SETTINGS_WRITE, MAX_NOTIFS, MAX_RECEIPTS,
};
use crate::ui::security::UiSecurityHooks;
use crate::ui::settings_store::{
    AudioOutputRoute, AudioPcmRingSpec, AudioStreamKind, ConsentScope, PersistencePosture,
    SettingsCategory, SoundMode, StoreError, SystemSettingsStore, STORE_ALL_CAPS,
};
pub use crate::ui::settings_store::ShellReticleMode;
use crate::ui::tokens::{
    LocaleId, TextScale, ThemeId, ThemePalette, CARD_GAP_PX, CONTENT_W, HANOIP_HEIGHT,
    HANOIP_WIDTH, MAIN_CANVAS_Y, NAV_BAR_Y, RADIUS_L, RADIUS_M, RADIUS_S, RADIUS_XL,
    SCREEN_MARGIN_X, STATUS_BAR_H,
};

pub const MAX_UI_TARGETS: usize = 64;
pub const LAUNCHER_QUERY_CAP: usize = 20;
pub const NAV_STACK_DEPTH: usize = 16;
pub const TOUCH_TRACE_CAP: usize = 48;
pub const UX_SWIPE_THRESHOLD_PX: u32 = 96;
pub const PANEL_DISMISS_THRESHOLD_PX: u32 = 112;
pub const EDGE_SWIPE_ZONE_PX: u32 = 36;
pub const GESTURE_HOLD_RECENTS_MS: u64 = 240;
pub const TAP_DRAG_SLOP_PX: u32 = 24;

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
            Self::AboutDevice => "About",
            Self::HardwareDiagnostics => "Diagnostics",
            Self::DisplayTest => "Display",
            Self::TouchTest => "Touch",
            Self::ClockApp => "Clock",
            Self::CalculatorApp => "Calc",
            Self::CalendarApp => "Cal",
            Self::ContactsApp => "Contacts",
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
            (LocaleId::Hindi, Self::AboutDevice) => "Ind OS परिचय",
            (LocaleId::Hindi, Self::HardwareDiagnostics) => "डेवलपर निदान",
            (LocaleId::Hindi, Self::DisplayTest) => "डिस्प्ले लैब",
            (LocaleId::Hindi, Self::TouchTest) => "स्पर्श कैनवास",
            (LocaleId::Hindi, Self::ClockApp) => "घड़ी",
            (LocaleId::Hindi, Self::CalculatorApp) => "कैलकुलेटर",
            (LocaleId::Hindi, Self::CalendarApp) => "कैलेंडर",
            (LocaleId::Hindi, Self::ContactsApp) => "संपर्क",
            (LocaleId::Tamil, Self::Home) => "முகப்பு",
            (LocaleId::Tamil, Self::AppLauncher) => "செயலிகள்",
            (LocaleId::Tamil, Self::QuickSettings) => "விரைவு",
            (LocaleId::Tamil, Self::Notifications) => "அறிவிப்புகள்",
            (LocaleId::Tamil, Self::Settings) => "அமைப்பு",
            (LocaleId::Tamil, Self::Recents) => "சமீபம்",
            (LocaleId::Tamil, Self::NotesApp) => "குறிப்புகள்",
            (LocaleId::Tamil, Self::WhyExplorer) => "ஏன் விளக்கம்",
            (LocaleId::Tamil, Self::AboutDevice) => "Ind OS விவரம்",
            (LocaleId::Tamil, Self::HardwareDiagnostics) => "வளர்ப்பாளர் ஆய்வு",
            (LocaleId::Tamil, Self::DisplayTest) => "திரை சோதனை",
            (LocaleId::Tamil, Self::TouchTest) => "தொடு களம்",
            (LocaleId::Tamil, Self::ClockApp) => "கடிகாரம்",
            (LocaleId::Tamil, Self::CalculatorApp) => "கணிப்பான்",
            (LocaleId::Tamil, Self::CalendarApp) => "நாட்காட்டி",
            (LocaleId::Tamil, Self::ContactsApp) => "தொடர்புகள்",
            (_, Self::Home) => "Ind OS",
            (_, Self::AppLauncher) => "Applications",
            (_, Self::QuickSettings) => "Quick Settings",
            (_, Self::Notifications) => "Notifications",
            (_, Self::Settings) => "Settings",
            (_, Self::Recents) => "Recent Apps",
            (_, Self::NotesApp) => "Notes",
            (_, Self::WhyExplorer) => "Why Explorer",
            (_, Self::AboutDevice) => "About Ind OS",
            (_, Self::HardwareDiagnostics) => "Developer Diagnostics",
            (_, Self::DisplayTest) => "Display Lab",
            (_, Self::TouchTest) => "Touch Canvas",
            (_, Self::ClockApp) => "Clock",
            (_, Self::CalculatorApp) => "Calculator",
            (_, Self::CalendarApp) => "Calendar",
            (_, Self::ContactsApp) => "Contacts",
        }
    }
}

pub const ALL_SHELL_SCREENS: [ShellScreen; 16] = [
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
];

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
    WifiDeleteProfile(u32),
    BtToggleRadio,
    BtScanNow,
    BtToggleDiscoverable,
    BtVerifyHciCodec,
    BtAttemptConnect(u32),
    BtUnpairDevice(u32),
    StepStreamVolume(AudioStreamKind, i8),
    SetSoundMode(SoundMode),
    SelectAudioRoute(AudioOutputRoute),
    ShowUnavailable(&'static str),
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

pub const LAUNCHER_CATALOG_LEN: usize = 14;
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
        title: "About Ind OS",
        short_label: "About",
        subtitle: "System overview & device edition",
        keywords: "about indos device moto g60 build info",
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
    pub wifi_icnss_base: u64,
    pub wifi_mac_valid: bool,
    pub wifi_mac: [u8; 6],
    pub wifi_status_label: &'static str,
    pub wifi_stage_detail: &'static str,
    pub wifi_power_on: bool,
    pub bt_dtb_present: bool,
    pub bt_driver_ready: bool,
    pub bt_hsuart_base: u64,
    pub bt_mac_valid: bool,
    pub bt_mac: [u8; 6],
    pub bt_status_label: &'static str,
    pub bt_stage_detail: &'static str,
    pub bt_power_on: bool,
    pub bt_fw_loaded: bool,
    pub wireless_power_summary: &'static str,
    pub audio_dtb_present: bool,
    pub audio_driver_ready: bool,
    pub audio_status_label: &'static str,
    pub haptics_dtb_present: bool,
    pub haptics_driver_ready: bool,
    pub haptics_status_label: &'static str,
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

impl SystemSnapshot {
    pub const fn empty() -> Self {
        Self {
            build_hash: "29E34AD4",
            fw_sha_short: "3C73387B",
            uptime_sec: 0,
            timer_live: false,
            cntfrq_hz: 19_200_000,
            total_ram_mb: 0,
            irq_ticks: 0,
            gic_live: false,
            display_verified: false,
            dsi_mode: "Unavailable",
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
            wifi_icnss_base: 0,
            wifi_mac_valid: false,
            wifi_mac: [0; 6],
            wifi_status_label: "UNPROBED (HOST)",
            wifi_stage_detail: "UNPROBED (HOST)",
            wifi_power_on: false,
            bt_dtb_present: false,
            bt_driver_ready: false,
            bt_hsuart_base: 0,
            bt_mac_valid: false,
            bt_mac: [0; 6],
            bt_status_label: "UNPROBED (HOST)",
            bt_stage_detail: "UNPROBED (HOST)",
            bt_power_on: false,
            bt_fw_loaded: false,
            wireless_power_summary: "RPMh unprobed (HOST)",
            audio_dtb_present: false,
            audio_driver_ready: false,
            audio_status_label: "UNPROBED (HOST)",
            haptics_dtb_present: false,
            haptics_driver_ready: false,
            haptics_status_label: "UNPROBED (HOST)",
        }
    }
}

pub struct TargetList {
    pub items: [UiTarget; MAX_UI_TARGETS],
    pub count: usize,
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
        }
    }

    pub fn push(&mut self, t: UiTarget) {
        if self.count < MAX_UI_TARGETS {
            self.items[self.count] = t;
            self.count += 1;
        }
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
        ShellScreen::Home | ShellScreen::AppLauncher | ShellScreen::QuickSettings | ShellScreen::Recents => None,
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
    }
}

pub const PERSIST_DIRTY_SETTINGS: u8 = 1 << 0;
pub const PERSIST_DIRTY_CALENDAR: u8 = 1 << 1;
pub const PERSIST_DIRTY_NOTES: u8 = 1 << 2;
pub const PERSIST_DIRTY_CLOCK: u8 = 1 << 3;
pub const PERSIST_DIRTY_CONTACTS: u8 = 1 << 4;
pub const PERSIST_DIRTY_NETCFG: u8 = 1 << 5;
pub const PERSIST_DIRTY_ALL: u8 = PERSIST_DIRTY_SETTINGS
    | PERSIST_DIRTY_CALENDAR
    | PERSIST_DIRTY_NOTES
    | PERSIST_DIRTY_CLOCK
    | PERSIST_DIRTY_CONTACTS
    | PERSIST_DIRTY_NETCFG;

pub struct IndosShellState {
    pub screen: ShellScreen,
    pub prev_screen: ShellScreen,
    pub nav_stack: [ShellScreen; NAV_STACK_DEPTH],
    pub nav_depth: usize,
    pub settings: SystemSettingsStore,
    pub settings_category: SettingsCategory,
    pub notifications: NotificationManager,
    pub runtime: AppRuntimeEngine,
    pub a11y_scanner: SwitchScannerState,
    pub clock_sec: u32,
    pub display_pattern: u8,
    pub pointer_x: u32,
    pub pointer_y: u32,
    pub pointer_down: bool,
    pub down_start_x: u32,
    pub down_start_y: u32,
    pub pointer_real_finger: bool,
    pub pointer_k58: bool,
    pub captured_target_idx: Option<usize>,
    pub focus_idx: usize,
    pub status_banner: &'static str,
    pub action_ticks: u32,
    pub transition_frames: u8,
    pub trace_pts: [TraceSample; TOUCH_TRACE_CAP],
    pub trace_count: usize,
    pub stroke_count: u32,
    pub sample_count: u32,
    pub active_stroke_open: bool,
    pub dirty_rect: Option<DirtyRect>,
    pub full_dirty: bool,
    pub security_hooks: UiSecurityHooks,
    pub last_audit_seq: Option<u64>,
    pub security_baseline_synced: bool,
    pub clock_app: ClockAppState,
    pub manual_epoch_override: Option<(i64, u64)>,
    pub last_mono_ms: u64,
    pub last_hw_epoch_sec: i64,
    pub last_hw_valid: bool,
    pub calculator: CalculatorState,
    pub calendar: CalendarState,
    pub contacts: ContactsState,
    pub wifi: WifiConfigState,
    pub wifi_hw_ready: bool,
    pub bluetooth: BtConfigState,
    pub bt_hw_ready: bool,
    pub audio_hw_ready: bool,
    pub haptics_hw_ready: bool,
    pub kbd_symbols: bool,
    pub today_utc_sec: i64,
    pub today_valid: bool,
    pub persisted_boot_count: u64,
    pub persist_dirty_flags: u8,
    pub persist_save_seq: u32,
    pub launcher_category: LauncherCategory,
    pub launcher_search_open: bool,
    pub launcher_query: [u8; LAUNCHER_QUERY_CAP],
    pub launcher_query_len: usize,
    pub active_gesture: ActiveGestureKind,
    pub gesture_down_ms: u64,
    pub gesture_hold_start_ms: Option<u64>,
    pub gesture_hold_anchor_x: u32,
    pub gesture_hold_anchor_y: u32,
    pub gesture_committed: bool,
    pub shade_expanded: bool,
    pub diag_ufs_page: bool,
    pub pending_power_action: Option<bool>,
    pub pending_wifi_hw_scan: bool,
    pub pending_bt_hw_scan: bool,
    pub pending_wifi_hw_toggle: Option<bool>,
    pub pending_bt_hw_toggle: Option<bool>,
    pub pending_wifi_hw_connect: Option<u32>,
    pub pending_bt_hw_connect: Option<u32>,
}

impl IndosShellState {
    pub const fn new() -> Self {
        Self::with_security_hooks(UiSecurityHooks::noop())
    }

    pub const fn with_security_hooks(security_hooks: UiSecurityHooks) -> Self {
        Self {
            screen: ShellScreen::Home,
            prev_screen: ShellScreen::Home,
            nav_stack: [ShellScreen::Home; NAV_STACK_DEPTH],
            nav_depth: 0,
            settings: SystemSettingsStore::new(),
            settings_category: SettingsCategory::Root,
            notifications: NotificationManager::new(),
            runtime: AppRuntimeEngine::new(),
            a11y_scanner: SwitchScannerState::new(),
            clock_sec: 0,
            display_pattern: 0,
            pointer_x: (HANOIP_WIDTH as u32) / 2,
            pointer_y: (HANOIP_HEIGHT as u32) / 2,
            pointer_down: false,
            down_start_x: 0,
            down_start_y: 0,
            pointer_real_finger: false,
            pointer_k58: false,
            captured_target_idx: None,
            focus_idx: 0,
            status_banner: "Welcome to Ind OS",
            action_ticks: 0,
            transition_frames: 0,
            trace_pts: [TraceSample {
                x: 0,
                y: 0,
                connected: false,
                is_real_finger: false,
            }; TOUCH_TRACE_CAP],
            trace_count: 0,
            stroke_count: 0,
            sample_count: 0,
            active_stroke_open: false,
            dirty_rect: None,
            full_dirty: true,
            security_hooks,
            last_audit_seq: None,
            security_baseline_synced: false,
            clock_app: ClockAppState::new(),
            manual_epoch_override: None,
            last_mono_ms: 0,
            last_hw_epoch_sec: 0,
            last_hw_valid: false,
            calculator: CalculatorState::new(),
            calendar: CalendarState::new(),
            contacts: ContactsState::new(),
            wifi: WifiConfigState::new(),
            wifi_hw_ready: false,
            bluetooth: BtConfigState::new(),
            bt_hw_ready: false,
            audio_hw_ready: false,
            haptics_hw_ready: false,
            kbd_symbols: false,
            today_utc_sec: 0,
            today_valid: false,
            persisted_boot_count: 0,
            persist_dirty_flags: 0,
            persist_save_seq: 0,
            launcher_category: LauncherCategory::All,
            launcher_search_open: false,
            launcher_query: [0u8; LAUNCHER_QUERY_CAP],
            launcher_query_len: 0,
            active_gesture: ActiveGestureKind::None,
            gesture_down_ms: 0,
            gesture_hold_start_ms: None,
            gesture_hold_anchor_x: 0,
            gesture_hold_anchor_y: 0,
            gesture_committed: false,
            shade_expanded: false,
            diag_ufs_page: false,
            pending_power_action: None,
            pending_wifi_hw_scan: false,
            pending_bt_hw_scan: false,
            pending_wifi_hw_toggle: None,
            pending_bt_hw_toggle: None,
            pending_wifi_hw_connect: None,
            pending_bt_hw_connect: None,
        }
    }

    pub fn launcher_query_str(&self) -> &str {
        core::str::from_utf8(&self.launcher_query[..self.launcher_query_len]).unwrap_or("")
    }

    pub fn launcher_push_char(&mut self, ch: u8) {
        if self.launcher_query_len < LAUNCHER_QUERY_CAP {
            self.launcher_query[self.launcher_query_len] = ch.to_ascii_lowercase();
            self.launcher_query_len += 1;
        }
    }

    pub fn launcher_pop_char(&mut self) {
        if self.launcher_query_len > 0 {
            self.launcher_query_len -= 1;
            self.launcher_query[self.launcher_query_len] = 0;
        }
    }

    pub fn launcher_clear_search(&mut self) {
        self.launcher_query = [0u8; LAUNCHER_QUERY_CAP];
        self.launcher_query_len = 0;
    }

    pub fn resolve_wall_time(&self, snap: &SystemSnapshot) -> (i64, u32, WallClockSource) {
        if let Some((base_utc, base_mono_ms)) = self.manual_epoch_override {
            let delta_ms = snap.monotonic_ms.saturating_sub(base_mono_ms);
            let sec = base_utc.saturating_add((delta_ms / 1000) as i64);
            let sub = (delta_ms % 1000) as u32;
            (sec, sub, WallClockSource::UserConfigured)
        } else {
            (snap.wall_epoch_sec, snap.wall_subsec_ms, snap.wall_source)
        }
    }

    pub fn sync_time_tick(&mut self, snap: &SystemSnapshot) {
        self.clock_sec = snap.uptime_sec;
        self.last_mono_ms = snap.monotonic_ms;
        self.last_hw_epoch_sec = snap.wall_epoch_sec;
        self.last_hw_valid = snap.wall_source.is_valid_wall_clock();
        self.wifi_hw_ready = snap.wifi_driver_ready;
        self.wifi.tick(snap.wifi_driver_ready, snap.monotonic_ms);
        self.bt_hw_ready = snap.bt_driver_ready;
        self.bluetooth.tick(snap.bt_driver_ready, snap.monotonic_ms);
        self.audio_hw_ready = snap.audio_driver_ready;
        self.haptics_hw_ready = snap.haptics_driver_ready;
        let (wall_epoch, _, wall_src) = self.resolve_wall_time(snap);
        let wall_valid = wall_src.is_valid_wall_clock();
        self.today_utc_sec = wall_epoch;
        self.today_valid = wall_valid;
        self.calendar.sync_initial_today(
            wall_epoch,
            wall_valid,
            self.settings.timezone().offset_sec(),
        );
        let mut due_ids = [0u32; MAX_CAL_EVENTS];
        let due_cnt = self
            .calendar
            .poll_due_reminders(wall_epoch, wall_valid, &mut due_ids);
        for &eid in &due_ids[..due_cnt] {
            if let Some(ev) = self.calendar.find_by_id(eid) {
                let mut tbuf = [0u8; 40];
                let mut r_pos = 0usize;
                for &b in ev.title_str().as_bytes() {
                    if r_pos < tbuf.len() {
                        tbuf[r_pos] = b;
                        r_pos += 1;
                    }
                }
                let body = core::str::from_utf8(&tbuf[..r_pos]).unwrap_or("Upcoming event");
                let _ = self.notifications.post(
                    CAP_NOTIFY_POST,
                    "indos.calendar",
                    "Calendar",
                    NotifPriority::High,
                    snap.uptime_sec,
                    "Calendar Reminder",
                    body,
                    None,
                );
                self.status_banner = "Calendar reminder";
                self.persist_dirty_flags |= PERSIST_DIRTY_CALENDAR;
                self.full_dirty = true;
            }
        }
        if self.clock_app.timer.tick(snap.monotonic_ms) {
            let _ = self.notifications.post(
                CAP_NOTIFY_POST,
                "indos.clock",
                "Clock",
                NotifPriority::High,
                snap.uptime_sec,
                "Timer Finished",
                "Countdown timer reached 00:00",
                None,
            );
            self.status_banner = "Timer expired";
            self.full_dirty = true;
        }
    }

    pub fn bind_security_hooks(&mut self, hooks: UiSecurityHooks) {
        self.security_hooks = hooks;
        self.security_baseline_synced = false;
    }

    pub fn sync_security_baseline(&mut self) {
        if self.security_baseline_synced {
            return;
        }
        let res = (self.security_hooks.sync_baseline)(
            self.settings.is_consent_granted(ConsentScope::TouchInput),
            self.settings.is_consent_granted(ConsentScope::DisplayOverlay),
            self.settings.is_consent_granted(ConsentScope::AisAdvisory),
            self.settings.is_consent_granted(ConsentScope::DevDiagnostics),
            self.notifications.ais_mode,
            self.clock_sec,
        );
        if res.broker_active && !res.applied {
            return;
        }
        self.security_baseline_synced = true;
        // Reconcile local AIS/Privacy state to authoritative kernel spine view (`HIGH-03`)
        if res.broker_active {
            self.notifications.ais_mode = res.effective_ais_mode;
            let _ = self.settings.set_consent(
                STORE_ALL_CAPS,
                ConsentScope::AisAdvisory,
                res.effective_ais_advisory,
                self.clock_sec,
            );
        }
        if res.audit_seq.is_some() {
            self.last_audit_seq = res.audit_seq;
        }
    }

    pub fn audit_log_len(&self) -> usize {
        (self.security_hooks.query_audit_count)()
    }

    /// Evaluates whether `scope` is currently permitted by BOTH local consent store AND kernel security spine (`HIGH-02`).
    pub fn is_scope_enforced(&self, scope: ConsentScope) -> bool {
        if !self.settings.is_consent_granted(scope) {
            return false;
        }
        if scope == ConsentScope::AisAdvisory && self.notifications.ais_mode == AisSafetyMode::Killed {
            return false;
        }
        (self.security_hooks.check_scope_permitted)(scope, self.clock_sec)
    }

    /// Evaluates whether an AIS advisory (`requires_execution_call=false`) or autonomous execution (`true`) is permitted (`HIGH-02`, `HIGH-03`).
    pub fn is_ais_action_permitted(&self, requires_execution_call: bool) -> bool {
        if !self.settings.is_consent_granted(ConsentScope::AisAdvisory) {
            return false;
        }
        let local_ok = match self.notifications.ais_mode {
            AisSafetyMode::Active => true,
            AisSafetyMode::Restricted => !requires_execution_call,
            AisSafetyMode::Killed => false,
        };
        if !local_ok {
            return false;
        }
        (self.security_hooks.check_ais_permitted)(requires_execution_call, self.clock_sec)
    }

    #[inline]
    pub const fn theme(&self) -> ThemeId {
        self.settings.theme()
    }

    #[inline]
    pub const fn text_scale(&self) -> TextScale {
        self.settings.text_scale()
    }

    #[inline]
    pub const fn locale(&self) -> LocaleId {
        self.settings.locale()
    }

    #[inline]
    pub const fn reticle_mode(&self) -> ShellReticleMode {
        self.settings.reticle_mode()
    }

    #[inline]
    pub const fn reduced_motion(&self) -> bool {
        self.settings.reduced_motion()
    }

    pub const fn magnifier_viewport(&self) -> MagnifierViewport {
        let eff_zoom = if self.settings.is_consent_granted(ConsentScope::DisplayOverlay) {
            self.settings.magnifier_percent()
        } else {
            100
        };
        MagnifierViewport::from_focus(
            eff_zoom,
            self.a11y_scanner.pan_focus_x,
            self.a11y_scanner.pan_focus_y,
        )
    }

    pub fn semantic_tree(&self) -> SemanticTree {
        let targets = layout_targets(self);
        build_semantic_tree(self, targets.slice())
    }

    pub fn sync_runtime_screen(&mut self) {
        if let Some(slot) = screen_to_app_slot(self.screen) {
            let _ = self.runtime.focus_app(APP_ALL_CAPS, slot, self.clock_sec);
        } else {
            self.runtime.move_foreground_to_background();
        }
    }

    pub fn mark_region_dirty(&mut self, r: DirtyRect) {
        self.dirty_rect = Some(match self.dirty_rect {
            Some(prev) => prev.union(r),
            None => r,
        });
    }

    pub fn reset_active_gesture(&mut self) {
        self.active_gesture = ActiveGestureKind::None;
        self.gesture_hold_start_ms = None;
        self.gesture_committed = false;
    }

    pub fn navigate_to(&mut self, next: ShellScreen) {
        self.reset_active_gesture();
        if self.screen == next {
            return;
        }
        if next == ShellScreen::Settings {
            self.settings_category = SettingsCategory::Root;
        }
        if next == ShellScreen::QuickSettings {
            self.shade_expanded = false;
        }
        if next != ShellScreen::AppLauncher {
            self.launcher_search_open = false;
        }
        if self.nav_depth < NAV_STACK_DEPTH {
            self.nav_stack[self.nav_depth] = self.screen;
            self.nav_depth += 1;
        } else {
            for i in 0..NAV_STACK_DEPTH - 1 {
                self.nav_stack[i] = self.nav_stack[i + 1];
            }
            self.nav_stack[NAV_STACK_DEPTH - 1] = self.screen;
        }
        self.prev_screen = self.screen;
        self.screen = next;
        self.sync_runtime_screen();
        self.focus_idx = 0;
        self.captured_target_idx = None;
        self.transition_frames = if self.settings.reduced_motion() { 0 } else { 1 };
        self.full_dirty = true;
    }

    pub fn navigate_back(&mut self) {
        self.reset_active_gesture();
        if self.screen == ShellScreen::Home {
            self.captured_target_idx = None;
            self.status_banner = "Home";
            return;
        }
        if self.screen == ShellScreen::CalendarApp
            && matches!(self.calendar.view, CalView::Detail(_) | CalView::Editor)
        {
            self.calendar.view = self.calendar.return_view;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "Returned to Calendar";
            self.full_dirty = true;
            return;
        }
        if self.screen == ShellScreen::ContactsApp {
            if !matches!(self.contacts.view, ContactsView::List) {
                self.contacts.view = match self.contacts.view {
                    ContactsView::Editor => self.contacts.return_view,
                    _ => ContactsView::List,
                };
                self.contacts.last_error = None;
                self.focus_idx = 0;
                self.captured_target_idx = None;
                self.status_banner = "Returned to Contacts";
                self.full_dirty = true;
                return;
            }
            if self.contacts.search_active {
                self.contacts.search_active = false;
                self.focus_idx = 0;
                self.captured_target_idx = None;
                self.status_banner = "Search keyboard closed";
                self.full_dirty = true;
                return;
            }
        }
        if self.screen == ShellScreen::AppLauncher && self.launcher_search_open {
            self.launcher_search_open = false;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "Search keyboard closed";
            self.full_dirty = true;
            return;
        }
        if self.screen == ShellScreen::QuickSettings && self.shade_expanded {
            self.shade_expanded = false;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "Collapsed Control Center";
            self.full_dirty = true;
            return;
        }
        if self.screen == ShellScreen::Settings && self.settings_category != SettingsCategory::Root {
            if self.settings_category == SettingsCategory::Network && self.wifi.view == WifiView::AddProfile {
                self.wifi.view = WifiView::Overview;
                self.wifi.last_error = None;
                self.focus_idx = 0;
                self.captured_target_idx = None;
                self.status_banner = "Wi-Fi & Network";
                self.full_dirty = true;
                return;
            }
            self.settings_category = SettingsCategory::Root;
            self.focus_idx = 0;
            self.captured_target_idx = None;
            self.status_banner = "All Settings";
            self.full_dirty = true;
            return;
        }
        if self.nav_depth > 0 {
            self.nav_depth -= 1;
            let parent = self.nav_stack[self.nav_depth];
            self.prev_screen = if self.nav_depth > 0 {
                self.nav_stack[self.nav_depth - 1]
            } else {
                ShellScreen::Home
            };
            self.screen = parent;
            self.status_banner = "Back";
        } else {
            self.prev_screen = ShellScreen::Home;
            self.screen = ShellScreen::Home;
            self.status_banner = "Home";
        }
        self.sync_runtime_screen();
        self.focus_idx = 0;
        self.captured_target_idx = None;
        self.transition_frames = if self.settings.reduced_motion() { 0 } else { 1 };
        self.full_dirty = true;
    }

    pub fn navigate_home(&mut self) {
        self.reset_active_gesture();
        self.prev_screen = self.screen;
        self.screen = ShellScreen::Home;
        self.settings_category = SettingsCategory::Root;
        self.launcher_search_open = false;
        self.shade_expanded = false;
        self.sync_runtime_screen();
        self.nav_depth = 0;
        self.focus_idx = 0;
        self.captured_target_idx = None;
        if self.prev_screen != ShellScreen::Home {
            self.transition_frames = if self.settings.reduced_motion() { 0 } else { 1 };
        }
        self.status_banner = "Welcome to Ind OS";
        self.full_dirty = true;
    }

    pub fn record_trace_point(&mut self, x: u32, y: u32, is_real_finger: bool, connect: bool) {
        if !connect {
            self.stroke_count = self.stroke_count.saturating_add(1);
        }
        self.sample_count = self.sample_count.saturating_add(1);
        let cap = TOUCH_TRACE_CAP.min(self.trace_count + 1);
        let mut i = cap.saturating_sub(1);
        while i > 0 {
            self.trace_pts[i] = self.trace_pts[i - 1];
            i -= 1;
        }
        self.trace_pts[0] = TraceSample {
            x,
            y,
            connected: connect,
            is_real_finger,
        };
        if self.trace_count < TOUCH_TRACE_CAP {
            self.trace_count += 1;
        }
    }

    pub fn clear_trace(&mut self) {
        self.trace_count = 0;
        self.stroke_count = 0;
        self.sample_count = 0;
        self.active_stroke_open = false;
        self.status_banner = "Canvas cleared";
        self.full_dirty = true;
    }
}

const NOTIF_VIEW_ROWS: usize = 6;

fn push_notif_list_targets(
    ui: &IndosShellState,
    t: &mut TargetList,
    next_id: &mut u8,
    start_y: u32,
) {
    let cw = CONTENT_W as u32;
    let mx = SCREEN_MARGIN_X as u32;
    let col_w = (cw - CARD_GAP_PX as u32) / 2;
    let col2_x = mx + col_w + CARD_GAP_PX as u32;

    t.push(UiTarget {
        id: *next_id,
        x: mx,
        y: start_y,
        w: col_w,
        h: 76,
        label: "Group by App",
        role: UiRole::ActionBtn,
        action: UiAction::ToggleNotifGrouping,
    });
    *next_id += 1;

    t.push(UiTarget {
        id: *next_id,
        x: col2_x,
        y: start_y,
        w: col_w,
        h: 76,
        label: "Clear Visible",
        role: UiRole::SecondaryCard,
        action: UiAction::ClearAllNotifs,
    });
    *next_id += 1;

    let mut items = [NotificationEntry::empty(); MAX_NOTIFS];
    let cnt = ui.notifications.collect_visible(&mut items).min(NOTIF_VIEW_ROWS);
    let list_y = start_y + 100;
    for i in 0..cnt {
        let ry = list_y + (i as u32) * 204;
        let id = items[i].id;
        t.push(UiTarget {
            id: *next_id,
            x: mx,
            y: ry,
            w: 780,
            h: 184,
            label: items[i].app_label,
            role: UiRole::PrimaryCard,
            action: UiAction::MarkNotifRead(id),
        });
        *next_id += 1;
        t.push(UiTarget {
            id: *next_id,
            x: mx + 796,
            y: ry,
            w: 212,
            h: 184,
            label: "Dismiss",
            role: UiRole::ActionBtn,
            action: UiAction::DismissNotif(id),
        });
        *next_id += 1;
    }
}

fn push_receipt_list_targets(
    ui: &IndosShellState,
    t: &mut TargetList,
    next_id: &mut u8,
    start_y: u32,
) {
    let mx = SCREEN_MARGIN_X as u32;
    let mut recs = [ConsentReceiptEntry::empty(); MAX_RECEIPTS];
    let cnt = ui.notifications.collect_active_receipts(&mut recs).min(NOTIF_VIEW_ROWS);
    for i in 0..cnt {
        let ry = start_y + (i as u32) * 204;
        let rid = recs[i].receipt_id;
        t.push(UiTarget {
            id: *next_id,
            x: mx + 796,
            y: ry,
            w: 212,
            h: 184,
            label: "Dismiss Receipt",
            role: UiRole::ActionBtn,
            action: UiAction::DismissReceipt(rid),
        });
        *next_id += 1;
    }
}

fn push_brightness_slider_targets(
    t: &mut TargetList,
    next_id: &mut u8,
    mx: u32,
    bar_y: u32,
    bar_h: u32,
) {
    let controls = [
        (mx + 24, 104u32, "Bright -", UiAction::StepBrightness(-10)),
        (mx + 144, 720u32, "Brightness Slider", UiAction::ApplyBrightnessBar),
        (mx + 880, 104u32, "Bright +", UiAction::StepBrightness(10)),
    ];
    for &(x, w, label, action) in controls.iter() {
        t.push(UiTarget {
            id: *next_id,
            x,
            y: bar_y,
            w,
            h: bar_h,
            label,
            role: UiRole::ActionBtn,
            action,
        });
        *next_id += 1;
    }
}

/// Authoritative single-source interactive layout table shared by rendering & touch routing.
pub fn layout_targets(ui: &IndosShellState) -> TargetList {
    let mut t = TargetList::new();
    let mut next_id = 0u8;

    // Zone 1: Status bar quick pull-down tap target (`targets[0]`)
    t.push(UiTarget {
        id: next_id,
        x: 0,
        y: 0,
        w: HANOIP_WIDTH as u32,
        h: STATUS_BAR_H as u32,
        label: "Quick Settings",
        role: UiRole::StatusBarPull,
        action: UiAction::OpenScreen(ShellScreen::QuickSettings),
    });
    next_id += 1;

    // Zone 3: Persistent Navigation Bar (`targets[1..=3]`)
    let nav_y = (NAV_BAR_Y + 16) as u32;
    for (nx, lbl, role, act) in [
        (24u32, "Back", UiRole::NavBackBtn, UiAction::NavBack),
        (372u32, "Home", UiRole::NavHomeBtn, UiAction::NavHome),
        (720u32, "Apps", UiRole::NavAppsBtn, UiAction::ToggleLauncher),
    ] {
        t.push(UiTarget {
            id: next_id,
            x: nx,
            y: nav_y,
            w: 336,
            h: 96,
            label: lbl,
            role,
            action: act,
        });
        next_id += 1;
    }

    let cw = CONTENT_W as u32; // 1008
    let mx = SCREEN_MARGIN_X as u32; // 36
    let col_w = (cw - CARD_GAP_PX as u32) / 2; // 494
    let col2_x = mx + col_w + CARD_GAP_PX as u32; // 550

    match ui.screen {
        ShellScreen::Home => {
            // Band 1: Architectural Hero Clock (`x = 36..720`) + Today Calendar Plaque (`x = 740..1044`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 96,
                w: 684,
                h: 256,
                label: "Open Clock",
                role: UiRole::PrimaryCard,
                action: UiAction::OpenApp(AppSlot::Clock),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: 740,
                y: 96,
                w: 304,
                h: 256,
                label: "Open Calendar Today",
                role: UiRole::PrimaryCard,
                action: UiAction::OpenApp(AppSlot::Calendar),
            });
            next_id += 1;

            // Band 2: Today's Schedule / Up Next Card (`y = 384..632`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 384,
                w: cw,
                h: 248,
                label: "Today's Schedule",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenApp(AppSlot::Calendar),
            });
            next_id += 1;

            // Band 3: Bento Dual Glance — Quick Note + Quick Controls (`y = 660..856`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 660,
                w: col_w,
                h: 196,
                label: "Quick Note",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenApp(AppSlot::Notes),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 660,
                w: col_w,
                h: 196,
                label: "Quick Controls",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::QuickSettings),
            });
            next_id += 1;

            // Band 4: Search Capsule (`y = 888..992`) -> Opens Launcher Search immediately
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 888,
                w: cw,
                h: 104,
                label: "Search Apps & Tools",
                role: UiRole::ActionBtn,
                action: UiAction::LauncherOpenSearch,
            });
            next_id += 1;

            // Band 5: Pinned Everyday Essentials Row (`y = 1100..1336`, 4 clean squircles)
            let row_xs = [36u32, 294, 552, 810];
            let row_apps = [
                ("Notes", UiAction::OpenApp(AppSlot::Notes)),
                ("Notifications", UiAction::OpenScreen(ShellScreen::Notifications)),
                ("Contacts", UiAction::OpenApp(AppSlot::Contacts)),
                ("Settings", UiAction::OpenScreen(ShellScreen::Settings)),
            ];
            for (i, &(lbl, act)) in row_apps.iter().enumerate() {
                t.push(UiTarget {
                    id: next_id,
                    x: row_xs[i],
                    y: 1100,
                    w: 234,
                    h: 236,
                    label: lbl,
                    role: UiRole::ActionBtn,
                    action: act,
                });
                next_id += 1;
            }

            // Band 6: Appearance Theme Swatch + Recent Apps Switcher (`y = 1384..1572`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1384,
                w: col_w,
                h: 188,
                label: "Appearance",
                role: UiRole::SecondaryCard,
                action: UiAction::CycleTheme,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 1384,
                w: col_w,
                h: 188,
                label: "Recent Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Recents),
            });
            next_id += 1;

            // Band 7: Quiet Privacy & System Overview Strip (`y = 1612..1764`)
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1612,
                w: cw,
                h: 152,
                label: "Privacy & System",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Settings),
            });
            next_id += 1;

            // Band 8: Floating Consumer Dock Capsule (`y = 1968..2212`, 4 core daily apps — zero dev tools)
            let dock_xs = [56u32, 300, 544, 788];
            let dock_apps = [
                ("Calendar", UiAction::OpenApp(AppSlot::Calendar)),
                ("Clock", UiAction::OpenApp(AppSlot::Clock)),
                ("Calculator", UiAction::OpenApp(AppSlot::Calculator)),
                ("All Apps", UiAction::OpenScreen(ShellScreen::AppLauncher)),
            ];
            for (i, &(lbl, act)) in dock_apps.iter().enumerate() {
                t.push(UiTarget {
                    id: next_id,
                    x: dock_xs[i],
                    y: 1982,
                    w: 236,
                    h: 216,
                    label: lbl,
                    role: UiRole::PrimaryCard,
                    action: act,
                });
                next_id += 1;
            }
            let _ = next_id;
        }
        ShellScreen::AppLauncher => {
            // Top-right Recents shortcut chip (`y = 108, h = 76`)
            t.push(UiTarget {
                id: next_id,
                x: 760,
                y: 108,
                w: 284,
                h: 76,
                label: "Recent Apps",
                role: UiRole::ActionBtn,
                action: UiAction::OpenScreen(ShellScreen::Recents),
            });
            next_id += 1;

            // Interactive Search Bar (`y = 228, h = 96`, clean 16px breathing below subtitle)
            let has_q = ui.launcher_query_len > 0;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 228,
                w: if has_q { 820 } else { cw },
                h: 96,
                label: "Search Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::LauncherToggleSearch,
            });
            next_id += 1;
            if has_q {
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 836,
                    y: 228,
                    w: 172,
                    h: 96,
                    label: "Clear Search",
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSearchClear,
                });
                next_id += 1;
            }

            // 4 Category filter pills (`y = 344, h = 72`, `w = 240`, gap `16`)
            for (i, &cat) in LauncherCategory::ALL.iter().enumerate() {
                t.push(UiTarget {
                    id: next_id,
                    x: mx + (i as u32) * 256,
                    y: 344,
                    w: 240,
                    h: 72,
                    label: cat.label(),
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSetCategory(cat),
                });
                next_id += 1;
            }

            let mut matched = [0usize; LAUNCHER_CATALOG_LEN];
            let m_cnt = filter_launcher_catalog(
                ui.launcher_category,
                ui.launcher_query_str(),
                &mut matched,
            );
            let default_sectioned = ui.launcher_category == LauncherCategory::All
                && ui.launcher_query_len == 0
                && !ui.launcher_search_open;

            if default_sectioned {
                // Section 1: Everyday (5 columns cleanly across `y = 508`, w=190, gap=14)
                let row5_xs = [36u32, 240, 444, 648, 852];
                for i in 0..5 {
                    let e = LAUNCHER_CATALOG[i];
                    t.push(UiTarget {
                        id: next_id,
                        x: row5_xs[i],
                        y: 508,
                        w: 190,
                        h: 232,
                        label: e.short_label,
                        role: UiRole::PrimaryCard,
                        action: e.action,
                    });
                    next_id += 1;
                }
                // Section 2: System & Intelligence (3 columns x 2 rows, `y = 836` and `y = 1074`)
                let row3_xs = [36u32, 380, 724];
                for slot in 0..6 {
                    let e = LAUNCHER_CATALOG[5 + slot];
                    let r = slot / 3;
                    let c = slot % 3;
                    t.push(UiTarget {
                        id: next_id,
                        x: row3_xs[c],
                        y: 836 + (r as u32) * 238,
                        w: 320,
                        h: 220,
                        label: e.short_label,
                        role: UiRole::SecondaryCard,
                        action: e.action,
                    });
                    next_id += 1;
                }
                // Section 3: Device Utilities (3 columns inside muted utilities band, `y = 1424 < 1700`)
                for slot in 0..3 {
                    let e = LAUNCHER_CATALOG[11 + slot];
                    t.push(UiTarget {
                        id: next_id,
                        x: row3_xs[slot],
                        y: 1424,
                        w: 320,
                        h: 216,
                        label: e.short_label,
                        role: UiRole::SecondaryCard,
                        action: e.action,
                    });
                    next_id += 1;
                }
                // Lower Quick Switch & Control Center Jump Cards (`y = 1768 >= 1700`)
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 1768,
                    w: col_w,
                    h: 156,
                    label: "Switch Apps",
                    role: UiRole::SecondaryCard,
                    action: UiAction::OpenScreen(ShellScreen::Recents),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: col2_x,
                    y: 1768,
                    w: col_w,
                    h: 156,
                    label: "Control Center",
                    role: UiRole::SecondaryCard,
                    action: UiAction::OpenScreen(ShellScreen::QuickSettings),
                });
                next_id += 1;
            } else if m_cnt == 0 {
                // Empty search state clear filter CTA
                t.push(UiTarget {
                    id: next_id,
                    x: 280,
                    y: 668,
                    w: 520,
                    h: 88,
                    label: "Show All Apps",
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSearchClear,
                });
                next_id += 1;
            } else {
                let max_vis = if ui.launcher_search_open { 6 } else { 11 };
                let show = m_cnt.min(max_vis);
                for i in 0..show {
                    let e = LAUNCHER_CATALOG[matched[i]];
                    let ry = 442 + (i as u32) * 132;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: ry,
                        w: cw,
                        h: 116,
                        label: e.title,
                        role: UiRole::PrimaryCard,
                        action: e.action,
                    });
                    next_id += 1;
                }
            }

            if ui.launcher_search_open {
                // Touch QWERTY keyboard tray (`y = 1720..2248`, keys strictly `[36, 1044)` bezel-safe)
                let row1: [(&str, u8); 10] = [
                    ("Q", b'q'), ("W", b'w'), ("E", b'e'), ("R", b'r'), ("T", b't'),
                    ("Y", b'y'), ("U", b'u'), ("I", b'i'), ("O", b'o'), ("P", b'p'),
                ];
                for (i, &(lbl, ch)) in row1.iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: 36 + (i as u32) * 102,
                        y: 1744,
                        w: 90,
                        h: 108,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: UiAction::LauncherSearchChar(ch),
                    });
                    next_id += 1;
                }
                let row2: [(&str, u8); 9] = [
                    ("A", b'a'), ("S", b's'), ("D", b'd'), ("F", b'f'), ("G", b'g'),
                    ("H", b'h'), ("J", b'j'), ("K", b'k'), ("L", b'l'),
                ];
                for (i, &(lbl, ch)) in row2.iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: 60 + (i as u32) * 108,
                        y: 1868,
                        w: 96,
                        h: 108,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: UiAction::LauncherSearchChar(ch),
                    });
                    next_id += 1;
                }
                let row3: [(&str, u8); 7] = [
                    ("Z", b'z'), ("X", b'x'), ("C", b'c'), ("V", b'v'),
                    ("B", b'b'), ("N", b'n'), ("M", b'm'),
                ];
                for (i, &(lbl, ch)) in row3.iter().enumerate() {
                    t.push(UiTarget {
                        id: next_id,
                        x: 36 + (i as u32) * 114,
                        y: 1992,
                        w: 102,
                        h: 108,
                        label: lbl,
                        role: UiRole::ActionBtn,
                        action: UiAction::LauncherSearchChar(ch),
                    });
                    next_id += 1;
                }
                t.push(UiTarget {
                    id: next_id,
                    x: 834,
                    y: 1992,
                    w: 210,
                    h: 108,
                    label: "Del",
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSearchBackspace,
                });
                next_id += 1;

                // Row 4: Clear | Space | Done (`y = 2116..2220`)
                t.push(UiTarget {
                    id: next_id,
                    x: 36,
                    y: 2116,
                    w: 224,
                    h: 104,
                    label: "Clear",
                    role: UiRole::SecondaryCard,
                    action: UiAction::LauncherSearchClear,
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: 276,
                    y: 2116,
                    w: 528,
                    h: 104,
                    label: "Space",
                    role: UiRole::ActionBtn,
                    action: UiAction::LauncherSearchChar(b' '),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: 820,
                    y: 2116,
                    w: 224,
                    h: 104,
                    label: "Done",
                    role: UiRole::PrimaryCard,
                    action: UiAction::LauncherToggleSearch,
                });
            }
            let _ = next_id;
        }
        ShellScreen::QuickSettings => {
            // Segmented Shade Bar (`targets[4..=6]`, `y = 232, h = 68`)
            let tab_w = 328u32;
            let tabs = [
                (mx, "Controls", ShadeViewTab::QuickControls),
                (mx + tab_w + 12, "Notifications", ShadeViewTab::Notifications),
                (mx + (tab_w + 12) * 2, "Receipts", ShadeViewTab::ConsentReceipts),
            ];
            for &(tx, lbl, tab) in tabs.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 232,
                    w: tab_w,
                    h: 68,
                    label: lbl,
                    role: UiRole::ActionBtn,
                    action: UiAction::SetShadeTab(tab),
                });
                next_id += 1;
            }

            // Header Expand / Collapse pill (`y = 114, h = 68`)
            t.push(UiTarget {
                id: next_id,
                x: 764,
                y: 114,
                w: 280,
                h: 68,
                label: if ui.shade_expanded { "Collapse" } else { "Expand" },
                role: UiRole::ActionBtn,
                action: UiAction::SetShadeExpanded(!ui.shade_expanded),
            });
            next_id += 1;

            match ui.notifications.active_tab {
                ShadeViewTab::QuickControls => {
                    let tiles = [
                        (
                            "Wi-Fi",
                            UiRole::SecondaryCard,
                            UiAction::OpenSettingsCategory(SettingsCategory::Network),
                        ),
                        (
                            "Bluetooth",
                            UiRole::SecondaryCard,
                            UiAction::OpenSettingsCategory(SettingsCategory::Bluetooth),
                        ),
                        ("Silent Mode", UiRole::ActionBtn, UiAction::ToggleSilentMode),
                        ("Do Not Disturb", UiRole::ActionBtn, UiAction::ToggleDnd),
                        ("Theme", UiRole::ActionBtn, UiAction::CycleTheme),
                        ("Text Size", UiRole::ActionBtn, UiAction::CycleTextScale),
                    ];
                    for (idx, &(lbl, role, act)) in tiles.iter().enumerate() {
                        let row = idx / 2;
                        let col = idx % 2;
                        t.push(UiTarget {
                            id: next_id,
                            x: if col == 0 { mx } else { col2_x },
                            y: 324 + (row as u32) * 154,
                            w: col_w,
                            h: 136,
                            label: lbl,
                            role,
                            action: act,
                        });
                        next_id += 1;
                    }
                    // Synchronized AIS Policy + 1-Tap Kill Switch Banner (`y = 786, h = 152`)
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 786,
                        w: 668,
                        h: 152,
                        label: "AIS Policy",
                        role: UiRole::SecondaryCard,
                        action: UiAction::CycleAisMode,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + 684,
                        y: 786,
                        w: 324,
                        h: 152,
                        label: "AIS Kill Switch",
                        role: UiRole::ActionBtn,
                        action: UiAction::ToggleAisKillSwitch,
                    });
                    next_id += 1;

                    if ui.shade_expanded {
                        // Expanded Control Center: Brightness Slider + Volume Stepper + Honest Vibrate + Footer
                        push_brightness_slider_targets(&mut t, &mut next_id, mx, 1020, 68);
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 1152,
                            w: 132,
                            h: 156,
                            label: "Vol -",
                            role: UiRole::ActionBtn,
                            action: UiAction::StepVolume(-10),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 536,
                            y: 1152,
                            w: 132,
                            h: 156,
                            label: "Vol +",
                            role: UiRole::ActionBtn,
                            action: UiAction::StepVolume(10),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 684,
                            y: 1152,
                            w: 324,
                            h: 156,
                            label: "Vibrate",
                            role: UiRole::UnavailableBtn,
                            action: UiAction::ShowUnavailable("Vibrate unavailable: QTI Haptics driver pending (SP-95)"),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 1328,
                            w: col_w,
                            h: 104,
                            label: "Notifications",
                            role: UiRole::SecondaryCard,
                            action: UiAction::SetShadeTab(ShadeViewTab::Notifications),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 1328,
                            w: col_w,
                            h: 104,
                            label: "All Settings",
                            role: UiRole::PrimaryCard,
                            action: UiAction::OpenScreen(ShellScreen::Settings),
                        });
                        let _ = next_id;
                    } else {
                        // Compact shade: Interactive Brightness Slider + Full Controls + All Settings
                        push_brightness_slider_targets(&mut t, &mut next_id, mx, 1004, 64);
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 1088,
                            w: col_w,
                            h: 104,
                            label: "Full Controls",
                            role: UiRole::SecondaryCard,
                            action: UiAction::SetShadeExpanded(true),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: col2_x,
                            y: 1088,
                            w: col_w,
                            h: 104,
                            label: "All Settings",
                            role: UiRole::PrimaryCard,
                            action: UiAction::OpenScreen(ShellScreen::Settings),
                        });
                        let _ = next_id;
                    }
                }
                ShadeViewTab::Notifications => {
                    push_notif_list_targets(ui, &mut t, &mut next_id, 324);
                }
                ShadeViewTab::ConsentReceipts => {
                    push_receipt_list_targets(ui, &mut t, &mut next_id, 324);
                }
            }
        }
        ShellScreen::Notifications => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 212,
                w: col_w,
                h: 72,
                label: "Do Not Disturb",
                role: UiRole::ActionBtn,
                action: UiAction::ToggleDnd,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 212,
                w: col_w,
                h: 72,
                label: "Consent Receipts",
                role: UiRole::SecondaryCard,
                action: UiAction::SetShadeTab(ShadeViewTab::ConsentReceipts),
            });
            next_id += 1;
            push_notif_list_targets(ui, &mut t, &mut next_id, 304);
        }
        ShellScreen::Settings => {
            if ui.settings_category != SettingsCategory::Root {
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: 204,
                    w: 360,
                    h: 72,
                    label: "All Settings",
                    role: UiRole::ActionBtn,
                    action: UiAction::SetSettingsCategory(SettingsCategory::Root),
                });
                next_id += 1;
            }
            match ui.settings_category {
                SettingsCategory::Root => {
                    let root_rows = [
                        (256u32, 84u32, "Wi-Fi & Network", UiAction::SetSettingsCategory(SettingsCategory::Network)),
                        (340u32, 84u32, "Bluetooth", UiAction::SetSettingsCategory(SettingsCategory::Bluetooth)),
                        (424u32, 84u32, "Sound & Audio", UiAction::SetSettingsCategory(SettingsCategory::Audio)),
                        (508u32, 84u32, "Appearance & Display", UiAction::SetSettingsCategory(SettingsCategory::Appearance)),
                        (592u32, 84u32, "Navigation & Touch", UiAction::SetSettingsCategory(SettingsCategory::Navigation)),
                        (676u32, 84u32, "Privacy & Consents", UiAction::SetSettingsCategory(SettingsCategory::Privacy)),
                        (760u32, 84u32, "Accessibility", UiAction::SetSettingsCategory(SettingsCategory::Accessibility)),
                        (844u32, 84u32, "System & Storage", UiAction::SetSettingsCategory(SettingsCategory::System)),
                        (992u32, 112u32, "About Ind OS", UiAction::OpenScreen(ShellScreen::AboutDevice)),
                        (1104u32, 112u32, "Developer Details & Diagnostics", UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)),
                    ];
                    for &(ry, rh, lbl, act) in root_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: rh,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::Audio => {
                    for (i, &mode) in SoundMode::ALL.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + (i as u32) * 344,
                            y: 572,
                            w: 320,
                            h: 84,
                            label: mode.label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::SetSoundMode(mode),
                        });
                        next_id += 1;
                    }
                    for (i, &stream) in AudioStreamKind::ALL.iter().enumerate() {
                        let ry = 684 + (i as u32) * 152;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 20,
                            y: ry + 22,
                            w: 120,
                            h: 88,
                            label: "-",
                            role: UiRole::ActionBtn,
                            action: UiAction::StepStreamVolume(stream, -10),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: mx + 832,
                            y: ry + 22,
                            w: 156,
                            h: 88,
                            label: "+",
                            role: UiRole::ActionBtn,
                            action: UiAction::StepStreamVolume(stream, 10),
                        });
                        next_id += 1;
                    }
                    for (i, &route) in AudioOutputRoute::ALL.iter().enumerate() {
                        let rx = if i % 2 == 0 { mx } else { col2_x };
                        let ry = 1176 + ((i / 2) as u32) * 104;
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: ry,
                            w: col_w,
                            h: 88,
                            label: route.label(),
                            role: UiRole::SecondaryCard,
                            action: UiAction::SelectAudioRoute(route),
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::Bluetooth => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 564,
                        w: col_w,
                        h: 88,
                        label: "Bluetooth Radio",
                        role: UiRole::PrimaryCard,
                        action: UiAction::BtToggleRadio,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 564,
                        w: col_w,
                        h: 88,
                        label: "Scan LE Devices",
                        role: UiRole::SecondaryCard,
                        action: UiAction::BtScanNow,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 668,
                        w: col_w,
                        h: 84,
                        label: "Discoverable",
                        role: UiRole::ActionBtn,
                        action: UiAction::BtToggleDiscoverable,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: col2_x,
                        y: 668,
                        w: col_w,
                        h: 84,
                        label: "Verify HCI Codec",
                        role: UiRole::SecondaryCard,
                        action: UiAction::BtVerifyHciCodec,
                    });
                    next_id += 1;
                    let mut row = 0u32;
                    for d in ui.bluetooth.devices.iter() {
                        if !d.active {
                            continue;
                        }
                        if row >= 4 {
                            break;
                        }
                        let ry = 840 + row * 140;
                        t.push(UiTarget {
                            id: next_id,
                            x: 596,
                            y: ry + 20,
                            w: 212,
                            h: 84,
                            label: "Connect",
                            role: UiRole::SecondaryCard,
                            action: UiAction::BtAttemptConnect(d.id),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: 824,
                            y: ry + 20,
                            w: 200,
                            h: 84,
                            label: "Unpair",
                            role: UiRole::ActionBtn,
                            action: UiAction::BtUnpairDevice(d.id),
                        });
                        next_id += 1;
                        row += 1;
                    }
                }
                SettingsCategory::Network => {
                    match ui.wifi.view {
                        WifiView::Overview => {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 564,
                                w: col_w,
                                h: 88,
                                label: "Wi-Fi Radio",
                                role: UiRole::PrimaryCard,
                                action: UiAction::WifiToggleRadio,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 564,
                                w: col_w,
                                h: 88,
                                label: "Scan Networks",
                                role: UiRole::SecondaryCard,
                                action: UiAction::WifiScanNow,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: 736,
                                y: 676,
                                w: 308,
                                h: 72,
                                label: "+ Add Network",
                                role: UiRole::PrimaryCard,
                                action: UiAction::WifiOpenAddProfile,
                            });
                            next_id += 1;
                            let mut row = 0u32;
                            for p in ui.wifi.profiles.iter() {
                                if !p.active {
                                    continue;
                                }
                                if row >= 5 {
                                    break;
                                }
                                let ry = 772 + row * 140;
                                t.push(UiTarget {
                                    id: next_id,
                                    x: 596,
                                    y: ry + 20,
                                    w: 212,
                                    h: 84,
                                    label: "Connect",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::WifiAttemptConnect(p.id),
                                });
                                next_id += 1;
                                t.push(UiTarget {
                                    id: next_id,
                                    x: 824,
                                    y: ry + 20,
                                    w: 200,
                                    h: 84,
                                    label: "Forget",
                                    role: UiRole::ActionBtn,
                                    action: UiAction::WifiDeleteProfile(p.id),
                                });
                                next_id += 1;
                                row += 1;
                            }
                        }
                        WifiView::AddProfile => {
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 316,
                                w: cw,
                                h: 112,
                                label: "SSID",
                                role: UiRole::SecondaryCard,
                                action: UiAction::WifiSetField(WifiEditorField::Ssid),
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 448,
                                w: col_w,
                                h: 88,
                                label: "Security",
                                role: UiRole::ActionBtn,
                                action: UiAction::WifiCycleSecurity,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 448,
                                w: col_w,
                                h: 88,
                                label: "Auto-Connect",
                                role: UiRole::ActionBtn,
                                action: UiAction::WifiToggleAutoConnect,
                            });
                            next_id += 1;
                            if ui.wifi.draft_security.requires_psk() {
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 556,
                                    w: cw,
                                    h: 112,
                                    label: "Passphrase",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::WifiSetField(WifiEditorField::Psk),
                                });
                                next_id += 1;
                            }
                            t.push(UiTarget {
                                id: next_id,
                                x: mx,
                                y: 692,
                                w: col_w,
                                h: 96,
                                label: "Cancel",
                                role: UiRole::SecondaryCard,
                                action: UiAction::WifiCancelAddProfile,
                            });
                            next_id += 1;
                            t.push(UiTarget {
                                id: next_id,
                                x: col2_x,
                                y: 692,
                                w: col_w,
                                h: 96,
                                label: "Save Network",
                                role: UiRole::PrimaryCard,
                                action: UiAction::WifiSaveProfile,
                            });
                            next_id += 1;
                            push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
                        }
                    }
                }
                SettingsCategory::Appearance => {
                    let themes = [
                        ThemeId::LightCrisp,
                        ThemeId::IndigoDark,
                        ThemeId::OledBlack,
                        ThemeId::AmberNight,
                    ];
                    for (idx, &th) in themes.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: if idx % 2 == 0 { mx } else { col2_x },
                            y: 316 + ((idx / 2) as u32) * 116,
                            w: col_w,
                            h: 100,
                            label: th.label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::SelectTheme(th),
                        });
                        next_id += 1;
                    }
                    let app_rows = [
                        (576u32, "Text Size", UiAction::CycleTextScale),
                        (688u32, "High Contrast Mode", UiAction::ToggleHighContrast),
                        (800u32, "Display Calibration", UiAction::OpenScreen(ShellScreen::DisplayTest)),
                    ];
                    for &(ry, lbl, act) in app_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 112,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                    push_brightness_slider_targets(&mut t, &mut next_id, mx, 1000, 68);
                }
                SettingsCategory::Navigation => {
                    let nav_rows = [
                        (316u32, "Motion & Transitions", UiAction::ToggleReducedMotion),
                        (428u32, "Touch Indicator", UiAction::ToggleReticle),
                        (540u32, "Touch Studio Canvas", UiAction::OpenScreen(ShellScreen::TouchTest)),
                    ];
                    for &(ry, lbl, act) in nav_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 112,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::Privacy => {
                    for (idx, &scope) in ConsentScope::ALL.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 428 + (idx as u32) * 116,
                            w: cw,
                            h: 108,
                            label: scope.label(),
                            role: UiRole::ActionBtn,
                            action: UiAction::ToggleConsent(scope),
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::Accessibility => {
                    let a11y_rows = [
                        (316u32, "High Contrast Mode", UiAction::ToggleHighContrast),
                        (428u32, "Text Size", UiAction::CycleTextScale),
                        (540u32, "Screen Magnifier", UiAction::CycleMagnifier),
                        (652u32, "Switch Access Scan", UiAction::ToggleSwitchAccess),
                        (764u32, "Reduce Motion", UiAction::ToggleReducedMotion),
                        (876u32, "Touch Indicator", UiAction::ToggleReticle),
                    ];
                    for &(ry, lbl, act) in a11y_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 112,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                SettingsCategory::System => {
                    let sys_rows = [
                        (316u32, "Time Zone", UiAction::CycleTimezone),
                        (412u32, "24-Hour Clock", UiAction::ToggleClock24h),
                        (508u32, "Language / Locale", UiAction::CycleLocale),
                        (604u32, "Verify Integrity Checksum", UiAction::VerifySettingsIntegrity),
                        (700u32, "Restore Factory Defaults", UiAction::ResetSettingsDefaults),
                        (796u32, "About Ind OS", UiAction::OpenScreen(ShellScreen::AboutDevice)),
                        (892u32, "Developer Diagnostics", UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)),
                    ];
                    for &(ry, lbl, act) in sys_rows.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: ry,
                            w: cw,
                            h: 96,
                            label: lbl,
                            role: UiRole::SecondaryCard,
                            action: act,
                        });
                        next_id += 1;
                    }
                    let bw = (cw - 20) / 2;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1236,
                        w: bw,
                        h: 88,
                        label: "Restart Device",
                        role: UiRole::ActionBtn,
                        action: UiAction::RestartDevice,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx + bw + 20,
                        y: 1236,
                        w: bw,
                        h: 88,
                        label: "Power Off",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ShutdownDevice,
                    });
                    next_id += 1;
                }
            }
            let _ = next_id;
        }
        ShellScreen::Recents => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 228,
                w: col_w,
                h: 72,
                label: "All Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::AppLauncher),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 228,
                w: col_w,
                h: 72,
                label: "Clear Unpinned",
                role: UiRole::ActionBtn,
                action: UiAction::ClearUnpinnedTasks,
            });
            next_id += 1;

            let mut slots = [AppSlot::Notes; MAX_APPS];
            let cnt = ui.runtime.collect_recents(&mut slots).min(4);
            for i in 0..cnt {
                let slot = slots[i];
                let ry = 324 + (i as u32) * 244;
                t.push(UiTarget {
                    id: next_id,
                    x: mx,
                    y: ry,
                    w: 640,
                    h: 224,
                    label: ui.runtime.instance(slot).manifest.title,
                    role: UiRole::PrimaryCard,
                    action: UiAction::OpenApp(slot),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 656,
                    y: ry,
                    w: 168,
                    h: 104,
                    label: "Pin",
                    role: UiRole::ActionBtn,
                    action: UiAction::ToggleAppPin(slot),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 840,
                    y: ry,
                    w: 168,
                    h: 104,
                    label: "Close",
                    role: UiRole::ActionBtn,
                    action: UiAction::CloseRecentsTask(slot),
                });
                next_id += 1;
                t.push(UiTarget {
                    id: next_id,
                    x: mx + 656,
                    y: ry + 120,
                    w: 352,
                    h: 104,
                    label: "Suspend",
                    role: UiRole::SecondaryCard,
                    action: UiAction::SuspendApp(slot),
                });
                next_id += 1;
            }
            let _ = next_id;
        }
        ShellScreen::NotesApp => {
            let hdr = [
                (mx, 320u32, "Next Note", UiAction::NoteNextDoc),
                (mx + 340, 320, "Save CRC32C", UiAction::NoteSave),
                (mx + 680, 328, "Clear Note", UiAction::NoteClear),
            ];
            for &(hx, hw, lbl, act) in hdr.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: hx,
                    y: 204,
                    w: hw,
                    h: 72,
                    label: lbl,
                    role: UiRole::ActionBtn,
                    action: act,
                });
                next_id += 1;
            }
            let chips = [
                (mx, 708u32, "OK", UiAction::NoteInsert(" OK")),
                (mx + 343, 708, "Touch", UiAction::NoteInsert(" Touch")),
                (mx + 686, 708, "Build", UiAction::NoteInsert(" Build")),
                (mx, 828, "Verify", UiAction::NoteInsert(" Verify")),
                (mx + 343, 828, "Sep -", UiAction::NoteInsert(" -")),
                (mx + 686, 828, "Backspace", UiAction::NoteBackspace),
            ];
            for &(cx, cy, lbl, act) in chips.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: cx,
                    y: cy,
                    w: 322,
                    h: 96,
                    label: lbl,
                    role: UiRole::SecondaryCard,
                    action: act,
                });
                next_id += 1;
            }
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 956,
                w: col_w,
                h: 96,
                label: "Recent Apps",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Recents),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 956,
                w: col_w,
                h: 96,
                label: "Fault Isolate Test",
                role: UiRole::ActionBtn,
                action: UiAction::SimulateAppFault(AppSlot::Notes),
            });
            let _ = next_id;
        }
        ShellScreen::WhyExplorer => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 204,
                w: col_w,
                h: 72,
                label: "Filter Timeline",
                role: UiRole::ActionBtn,
                action: UiAction::CycleWhyFilter,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 204,
                w: col_w,
                h: 72,
                label: "Privacy Consents",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::Settings),
            });
            let _ = next_id;
        }
        ShellScreen::AboutDevice => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1096,
                w: cw,
                h: 116,
                label: "Developer Details & Diagnostics",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::HardwareDiagnostics),
            });
            let _ = next_id;
        }
        ShellScreen::HardwareDiagnostics => {
            let btn3_w = (cw - 32) / 3;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 216,
                w: btn3_w,
                h: 72,
                label: "Re-probe Touch",
                role: UiRole::PrimaryCard,
                action: UiAction::ReprobeTouchIc,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx + btn3_w + 16,
                y: 216,
                w: btn3_w,
                h: 72,
                label: "Touch Canvas",
                role: UiRole::SecondaryCard,
                action: UiAction::OpenScreen(ShellScreen::TouchTest),
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx + (btn3_w + 16) * 2,
                y: 216,
                w: btn3_w,
                h: 72,
                label: if ui.diag_ufs_page { "Overview" } else { "UFS U0-B Map" },
                role: UiRole::SecondaryCard,
                action: UiAction::ToggleDiagUfsPage,
            });
            let _ = next_id;
        }
        ShellScreen::DisplayTest => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 248,
                w: cw,
                h: 1620,
                label: "Pattern Viewport",
                role: UiRole::CanvasSurface,
                action: UiAction::NextDisplayPattern,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 1924,
                w: col_w,
                h: 104,
                label: "Previous",
                role: UiRole::SecondaryCard,
                action: UiAction::PrevDisplayPattern,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: col2_x,
                y: 1924,
                w: col_w,
                h: 104,
                label: "Next Pattern",
                role: UiRole::PrimaryCard,
                action: UiAction::NextDisplayPattern,
            });
            let _ = next_id;
        }
        ShellScreen::TouchTest => {
            t.push(UiTarget {
                id: next_id,
                x: mx,
                y: 352,
                w: cw,
                h: 1540,
                label: "Touch Studio Canvas",
                role: UiRole::CanvasSurface,
                action: UiAction::TouchCanvasSample,
            });
            next_id += 1;
            t.push(UiTarget {
                id: next_id,
                x: 330,
                y: 1940,
                w: 420,
                h: 104,
                label: "Clear Canvas",
                role: UiRole::ActionBtn,
                action: UiAction::ClearTouchPad,
            });
            let _ = next_id;
        }
        ShellScreen::ClockApp => {
            // Mode Tabs (`targets[4..=6]`, `y = 228, h = 76`)
            let tabs = [
                (48u32, "Clock", ClockTab::Clock),
                (384u32, "Stopwatch", ClockTab::Stopwatch),
                (720u32, "Timer", ClockTab::Timer),
            ];
            for &(tx, lbl, tab) in tabs.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 228,
                    w: 312,
                    h: 76,
                    label: lbl,
                    role: UiRole::PrimaryCard,
                    action: UiAction::SetClockTab(tab),
                });
                next_id += 1;
            }
            match ui.clock_app.tab {
                ClockTab::Clock => {
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 732,
                        w: cw,
                        h: 116,
                        label: "Time Zone",
                        role: UiRole::SecondaryCard,
                        action: UiAction::CycleTimezone,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 868,
                        w: cw,
                        h: 116,
                        label: "24-Hour Clock",
                        role: UiRole::SecondaryCard,
                        action: UiAction::ToggleClock24h,
                    });
                    next_id += 1;
                    let row1 = [
                        (48u32, 230u32, "-1h", UiAction::AdjustWallTimeSec(-3600)),
                        (298u32, 230u32, "+1h", UiAction::AdjustWallTimeSec(3600)),
                        (548u32, 230u32, "-15m", UiAction::AdjustWallTimeSec(-900)),
                        (798u32, 234u32, "+15m", UiAction::AdjustWallTimeSec(900)),
                    ];
                    for &(rx, rw, lbl, act) in row1.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: 1024,
                            w: rw,
                            h: 96,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                    let row2 = [
                        (48u32, "-1 Day", UiAction::AdjustWallTimeSec(-86_400)),
                        (384u32, "+1 Day", UiAction::AdjustWallTimeSec(86_400)),
                        (720u32, "Sync RTC", UiAction::SyncHardwareRtc),
                    ];
                    for &(rx, lbl, act) in row2.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: 1140,
                            w: 312,
                            h: 96,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                ClockTab::Stopwatch => {
                    let sw_btns = [
                        (48u32, if ui.clock_app.stopwatch.running { "Pause" } else { "Start" }, UiAction::ClockStopwatchToggle),
                        (384u32, "Lap", UiAction::ClockStopwatchLap),
                        (720u32, "Reset", UiAction::ClockStopwatchReset),
                    ];
                    for &(bx, lbl, act) in sw_btns.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: bx,
                            y: 820,
                            w: 312,
                            h: 108,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                ClockTab::Timer => {
                    let presets = [
                        (48u32, 230u32, "-10s", UiAction::ClockTimerAdjustSec(-10)),
                        (298u32, 230u32, "+10s", UiAction::ClockTimerAdjustSec(10)),
                        (548u32, 230u32, "+1m", UiAction::ClockTimerAdjustSec(60)),
                        (798u32, 234u32, "+5m", UiAction::ClockTimerAdjustSec(300)),
                    ];
                    for &(rx, rw, lbl, act) in presets.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: rx,
                            y: 780,
                            w: rw,
                            h: 96,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                    let act_btns = [
                        (48u32, if ui.clock_app.timer.running { "Pause" } else { "Start" }, UiAction::ClockTimerToggle),
                        (384u32, "Dismiss", UiAction::ClockTimerDismiss),
                        (720u32, "Reset", UiAction::ClockTimerReset),
                    ];
                    for &(bx, lbl, act) in act_btns.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: bx,
                            y: 916,
                            w: 312,
                            h: 108,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
            }
            let _ = next_id;
        }
        ShellScreen::CalculatorApp => {
            // Mode Tabs (`targets[4..=6]`, `y = 228, h = 76`)
            let tabs = [
                (48u32, "Standard", CalcTab::Standard),
                (384u32, "Scientific", CalcTab::Scientific),
                (720u32, "History", CalcTab::History),
            ];
            for &(tx, lbl, tab) in tabs.iter() {
                t.push(UiTarget {
                    id: next_id,
                    x: tx,
                    y: 228,
                    w: 312,
                    h: 76,
                    label: lbl,
                    role: UiRole::PrimaryCard,
                    action: UiAction::SetCalcTab(tab),
                });
                next_id += 1;
            }
            match ui.calculator.tab {
                CalcTab::Standard => {
                    let cols = [48u32, 300, 552, 804];
                    let rows = [628u32, 798, 968, 1138, 1308];
                    let keys: [[(&'static str, CalcKey); 4]; 5] = [
                        [("AC", CalcKey::ClearAll), ("( )", CalcKey::SmartParen), ("%", CalcKey::Percent), ("/", CalcKey::Div)],
                        [("7", CalcKey::Digit(7)), ("8", CalcKey::Digit(8)), ("9", CalcKey::Digit(9)), ("*", CalcKey::Mul)],
                        [("4", CalcKey::Digit(4)), ("5", CalcKey::Digit(5)), ("6", CalcKey::Digit(6)), ("-", CalcKey::Sub)],
                        [("1", CalcKey::Digit(1)), ("2", CalcKey::Digit(2)), ("3", CalcKey::Digit(3)), ("+", CalcKey::Add)],
                        [("<-", CalcKey::Backspace), ("0", CalcKey::Digit(0)), (".", CalcKey::Dot), ("=", CalcKey::Equals)],
                    ];
                    for (r, &ry) in rows.iter().enumerate() {
                        for (c, &rx) in cols.iter().enumerate() {
                            let (lbl, key) = keys[r][c];
                            t.push(UiTarget {
                                id: next_id,
                                x: rx,
                                y: ry,
                                w: 228,
                                h: 150,
                                label: lbl,
                                role: UiRole::ActionBtn,
                                action: UiAction::CalcPress(key),
                            });
                            next_id += 1;
                        }
                    }
                }
                CalcTab::Scientific => {
                    // Angle Mode toggle (`targets[7]`, sits in top-right of readout header `y=344`)
                    t.push(UiTarget {
                        id: next_id,
                        x: 796,
                        y: 344,
                        w: 216,
                        h: 72,
                        label: if ui.calculator.deg_mode { "DEG" } else { "RAD" },
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcPress(CalcKey::ToggleAngleMode),
                    });
                    next_id += 1;
                    let cols = [48u32, 248, 448, 648, 848];
                    let rows = [598u32, 738, 878, 1018, 1158, 1298];
                    let keys: [[(&'static str, CalcKey); 5]; 6] = [
                        [("sin", CalcKey::Sin), ("cos", CalcKey::Cos), ("tan", CalcKey::Tan), ("ln", CalcKey::Ln), ("log", CalcKey::Log10)],
                        [("AC", CalcKey::ClearAll), ("(", CalcKey::LeftParen), (")", CalcKey::RightParen), ("<-", CalcKey::Backspace), ("/", CalcKey::Div)],
                        [("7", CalcKey::Digit(7)), ("8", CalcKey::Digit(8)), ("9", CalcKey::Digit(9)), ("sqrt", CalcKey::Sqrt), ("*", CalcKey::Mul)],
                        [("4", CalcKey::Digit(4)), ("5", CalcKey::Digit(5)), ("6", CalcKey::Digit(6)), ("^", CalcKey::Pow), ("-", CalcKey::Sub)],
                        [("1", CalcKey::Digit(1)), ("2", CalcKey::Digit(2)), ("3", CalcKey::Digit(3)), ("%", CalcKey::Percent), ("+", CalcKey::Add)],
                        [("pi", CalcKey::Pi), ("0", CalcKey::Digit(0)), (".", CalcKey::Dot), ("e", CalcKey::E), ("=", CalcKey::Equals)],
                    ];
                    for (r, &ry) in rows.iter().enumerate() {
                        for (c, &rx) in cols.iter().enumerate() {
                            let (lbl, key) = keys[r][c];
                            t.push(UiTarget {
                                id: next_id,
                                x: rx,
                                y: ry,
                                w: 184,
                                h: 122,
                                label: lbl,
                                role: UiRole::ActionBtn,
                                action: UiAction::CalcPress(key),
                            });
                            next_id += 1;
                        }
                    }
                }
                CalcTab::History => {
                    t.push(UiTarget {
                        id: next_id,
                        x: 712,
                        y: 328,
                        w: 320,
                        h: 84,
                        label: "Clear History",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalcClearHistory,
                    });
                    next_id += 1;
                    let show = (ui.calculator.history_count as usize).min(8);
                    for i in 0..show {
                        t.push(UiTarget {
                            id: next_id,
                            x: mx,
                            y: 436 + (i as u32) * 124,
                            w: cw,
                            h: 104,
                            label: "Recall Calculation",
                            role: UiRole::SecondaryCard,
                            action: UiAction::CalcPress(CalcKey::RecallHistory(i)),
                        });
                        next_id += 1;
                    }
                }
            }
            let _ = next_id;
        }
        ShellScreen::CalendarApp => {
            let tz_off = ui.settings.timezone().offset_sec();
            match ui.calendar.view {
                CalView::Month | CalView::Week | CalView::Day | CalView::Agenda => {
                    // View Tabs (`targets[4..=7]`, `y = 220, h = 72`)
                    let views = [
                        (48u32, "Month", CalView::Month),
                        (298u32, "Week", CalView::Week),
                        (548u32, "Day", CalView::Day),
                        (798u32, "Agenda", CalView::Agenda),
                    ];
                    for &(vx, lbl, v) in views.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: vx,
                            y: 220,
                            w: 234,
                            h: 72,
                            label: lbl,
                            role: UiRole::PrimaryCard,
                            action: UiAction::SetCalView(v),
                        });
                        next_id += 1;
                    }
                    // Header Action Bar (`y = 312, h = 76`)
                    if !matches!(ui.calendar.view, CalView::Agenda) {
                        t.push(UiTarget {
                            id: next_id,
                            x: 48,
                            y: 312,
                            w: 120,
                            h: 76,
                            label: "<",
                            role: UiRole::ActionBtn,
                            action: UiAction::CalStepPeriod(-1),
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: 548,
                            y: 312,
                            w: 148,
                            h: 76,
                            label: "Today",
                            role: UiRole::ActionBtn,
                            action: UiAction::CalGoToday,
                        });
                        next_id += 1;
                        t.push(UiTarget {
                            id: next_id,
                            x: 708,
                            y: 312,
                            w: 120,
                            h: 76,
                            label: ">",
                            role: UiRole::ActionBtn,
                            action: UiAction::CalStepPeriod(1),
                        });
                        next_id += 1;
                    } else {
                        t.push(UiTarget {
                            id: next_id,
                            x: 676,
                            y: 312,
                            w: 156,
                            h: 76,
                            label: "Today",
                            role: UiRole::ActionBtn,
                            action: UiAction::CalGoToday,
                        });
                        next_id += 1;
                    }
                    t.push(UiTarget {
                        id: next_id,
                        x: 844,
                        y: 312,
                        w: 188,
                        h: 76,
                        label: "+ New",
                        role: UiRole::PrimaryCard,
                        action: UiAction::CalNewEvent,
                    });
                    next_id += 1;

                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    match ui.calendar.view {
                        CalView::Month => {
                            let sel = ui.calendar.selected_date;
                            let (first_wd, dim, _) = month_grid_info(sel.year, sel.month);
                            for day in 1..=dim {
                                let cell = (first_wd as usize) + ((day - 1) as usize);
                                let row = (cell / 7) as u32;
                                let col = (cell % 7) as u32;
                                t.push(UiTarget {
                                    id: next_id,
                                    x: 48 + col * 142,
                                    y: 456 + row * 98,
                                    w: 132,
                                    h: 88,
                                    label: "Select Date",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalSelectDate(CivilDate::new(sel.year, sel.month, day)),
                                });
                                next_id += 1;
                            }
                            let cnt = ui.calendar.events_for_date(sel, tz_off, &mut idxs).min(3);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 1136 + (i as u32) * 136,
                                    w: cw,
                                    h: 116,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        CalView::Week => {
                            let wk_start = ui.calendar.selected_date.week_start_sunday();
                            for col in 0..7u32 {
                                let d = wk_start.add_days(col as i32);
                                t.push(UiTarget {
                                    id: next_id,
                                    x: 48 + col * 142,
                                    y: 416,
                                    w: 132,
                                    h: 104,
                                    label: "Select Day",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalSelectDate(d),
                                });
                                next_id += 1;
                            }
                            let cnt = ui.calendar.events_in_range(wk_start, 7, tz_off, &mut idxs).min(6);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 604 + (i as u32) * 136,
                                    w: cw,
                                    h: 118,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        CalView::Day => {
                            let cnt = ui.calendar.events_for_date(ui.calendar.selected_date, tz_off, &mut idxs).min(7);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 524 + (i as u32) * 136,
                                    w: cw,
                                    h: 120,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        CalView::Agenda => {
                            let anchor = ui.calendar.selected_date.at_local_hm_to_utc(0, 0, tz_off);
                            let cnt = ui.calendar.upcoming_events(anchor, &mut idxs).min(8);
                            for i in 0..cnt {
                                let ev = ui.calendar.events[idxs[i]];
                                t.push(UiTarget {
                                    id: next_id,
                                    x: mx,
                                    y: 416 + (i as u32) * 136,
                                    w: cw,
                                    h: 120,
                                    label: "Open Event",
                                    role: UiRole::SecondaryCard,
                                    action: UiAction::CalOpenDetail(ev.id),
                                });
                                next_id += 1;
                            }
                        }
                        _ => {}
                    }
                }
                CalView::Detail(eid) => {
                    let btns = [
                        (48u32, "Edit", UiAction::CalEditEvent(eid)),
                        (384u32, "Delete", UiAction::CalDeleteEvent(eid)),
                        (720u32, "Back", UiAction::CalEditorCancel),
                    ];
                    for &(bx, lbl, act) in btns.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: bx,
                            y: 816,
                            w: 312,
                            h: 104,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                }
                CalView::Editor => {
                    // Field Tabs (`targets[4..=6]`, `y = 220, h = 72`)
                    let ftabs = [
                        (48u32, "Title*", CalEditorField::Title),
                        (384u32, "Location", CalEditorField::Location),
                        (720u32, "Notes", CalEditorField::Notes),
                    ];
                    for &(fx, lbl, fld) in ftabs.iter() {
                        t.push(UiTarget {
                            id: next_id,
                            x: fx,
                            y: 220,
                            w: 312,
                            h: 72,
                            label: lbl,
                            role: UiRole::PrimaryCard,
                            action: UiAction::CalSetEditorField(fld),
                        });
                        next_id += 1;
                    }
                    // Phrase Chips Row 1 (`y = 508, h = 72`, 4 chips)
                    let row1: [&'static str; 4] = match ui.calendar.draft.active_field {
                        CalEditorField::Title => ["Team Sync", "Doctor", "Lunch", "Flight"],
                        CalEditorField::Location => ["Office", "Home", "Clinic", "Lab"],
                        CalEditorField::Notes => ["Bring ID", "Slides", "Priority", "Verify"],
                    };
                    let xs1 = [48u32, 300, 552, 804];
                    for (i, &lbl) in row1.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: xs1[i],
                            y: 508,
                            w: 228,
                            h: 72,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::CalEditorAppend(lbl),
                        });
                        next_id += 1;
                    }
                    // Phrase + Edit Chips Row 2 (`y = 594, h = 72`, 5 chips)
                    let row2: [(&'static str, UiAction); 5] = match ui.calendar.draft.active_field {
                        CalEditorField::Title => [
                            ("Review", UiAction::CalEditorAppend("Review")),
                            ("Release", UiAction::CalEditorAppend("Release")),
                            ("Dinner", UiAction::CalEditorAppend("Dinner")),
                            ("<-", UiAction::CalEditorBackspace),
                            ("Clr", UiAction::CalEditorClearField),
                        ],
                        CalEditorField::Location => [
                            ("Room 2", UiAction::CalEditorAppend("Room 2")),
                            ("City", UiAction::CalEditorAppend("Bengaluru")),
                            ("Remote", UiAction::CalEditorAppend("Remote")),
                            ("<-", UiAction::CalEditorBackspace),
                            ("Clr", UiAction::CalEditorClearField),
                        ],
                        CalEditorField::Notes => [
                            ("Agenda", UiAction::CalEditorAppend("Agenda")),
                            ("Ready", UiAction::CalEditorAppend("Ready")),
                            ("Urgent", UiAction::CalEditorAppend("Urgent")),
                            ("<-", UiAction::CalEditorBackspace),
                            ("Clr", UiAction::CalEditorClearField),
                        ],
                    };
                    let xs2 = [48u32, 248, 448, 648, 848];
                    for (i, &(lbl, act)) in row2.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: xs2[i],
                            y: 594,
                            w: 184,
                            h: 72,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: act,
                        });
                        next_id += 1;
                    }
                    // Start Date/Time Adjusters (`y = 752, h = 76`, 6 chips)
                    let steps = [
                        ("-1d", -86_400i64),
                        ("+1d", 86_400),
                        ("-1h", -3600),
                        ("+1h", 3600),
                        ("-15m", -900),
                        ("+15m", 900),
                    ];
                    for (i, &(lbl, delta)) in steps.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: 48 + (i as u32) * 166,
                            y: 752,
                            w: 154,
                            h: 76,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::CalEditorShiftStartSec(delta),
                        });
                        next_id += 1;
                    }
                    // End Date/Time Adjusters (`y = 918, h = 76`, 6 chips)
                    for (i, &(lbl, delta)) in steps.iter().enumerate() {
                        t.push(UiTarget {
                            id: next_id,
                            x: 48 + (i as u32) * 166,
                            y: 918,
                            w: 154,
                            h: 76,
                            label: lbl,
                            role: UiRole::ActionBtn,
                            action: UiAction::CalEditorShiftEndSec(delta),
                        });
                        next_id += 1;
                    }
                    // Reminder Selector (`y = 1030, h = 88`)
                    t.push(UiTarget {
                        id: next_id,
                        x: mx,
                        y: 1030,
                        w: cw,
                        h: 88,
                        label: "Reminder Alert",
                        role: UiRole::SecondaryCard,
                        action: UiAction::CalEditorCycleReminder,
                    });
                    next_id += 1;
                    // Footer Cancel / Save (`y = 1200, h = 104`)
                    t.push(UiTarget {
                        id: next_id,
                        x: 48,
                        y: 1200,
                        w: 476,
                        h: 104,
                        label: "Cancel",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalEditorCancel,
                    });
                    next_id += 1;
                    t.push(UiTarget {
                        id: next_id,
                        x: 556,
                        y: 1200,
                        w: 476,
                        h: 104,
                        label: "Save Event",
                        role: UiRole::ActionBtn,
                        action: UiAction::CalEditorSave,
                    });
                    next_id += 1;
                }
            }
            let _ = next_id;
        }
        ShellScreen::ContactsApp => {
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
                        push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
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
                    push_text_keyboard_targets(&mut t, &mut next_id, ui.kbd_symbols);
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
        }
    }
    t
}

fn push_text_keyboard_targets(t: &mut TargetList, next_id: &mut u8, sym_mode: bool) {
    let row1: [(&str, u8); 10] = if sym_mode {
        [
            ("1", b'1'), ("2", b'2'), ("3", b'3'), ("4", b'4'), ("5", b'5'),
            ("6", b'6'), ("7", b'7'), ("8", b'8'), ("9", b'9'), ("0", b'0'),
        ]
    } else {
        [
            ("Q", b'q'), ("W", b'w'), ("E", b'e'), ("R", b'r'), ("T", b't'),
            ("Y", b'y'), ("U", b'u'), ("I", b'i'), ("O", b'o'), ("P", b'p'),
        ]
    };
    for (i, &(lbl, ch)) in row1.iter().enumerate() {
        t.push(UiTarget {
            id: *next_id,
            x: 36 + (i as u32) * 102,
            y: 1744,
            w: 90,
            h: 108,
            label: lbl,
            role: UiRole::ActionBtn,
            action: UiAction::TextKeyChar(ch),
        });
        *next_id += 1;
    }
    let row2: [(&str, u8); 9] = if sym_mode {
        [
            ("+", b'+'), ("-", b'-'), ("(", b'('), (")", b')'), (".", b'.'),
            ("_", b'_'), ("@", b'@'), ("/", b'/'), ("#", b'#'),
        ]
    } else {
        [
            ("A", b'a'), ("S", b's'), ("D", b'd'), ("F", b'f'), ("G", b'g'),
            ("H", b'h'), ("J", b'j'), ("K", b'k'), ("L", b'l'),
        ]
    };
    for (i, &(lbl, ch)) in row2.iter().enumerate() {
        t.push(UiTarget {
            id: *next_id,
            x: 60 + (i as u32) * 108,
            y: 1868,
            w: 96,
            h: 108,
            label: lbl,
            role: UiRole::ActionBtn,
            action: UiAction::TextKeyChar(ch),
        });
        *next_id += 1;
    }
    let row3: [(&str, u8); 7] = if sym_mode {
        [
            (",", b','), (":", b':'), (";", b';'), ("!", b'!'),
            ("&", b'&'), ("?", b'?'), ("*", b'*'),
        ]
    } else {
        [
            ("Z", b'z'), ("X", b'x'), ("C", b'c'), ("V", b'v'),
            ("B", b'b'), ("N", b'n'), ("M", b'm'),
        ]
    };
    for (i, &(lbl, ch)) in row3.iter().enumerate() {
        t.push(UiTarget {
            id: *next_id,
            x: 36 + (i as u32) * 114,
            y: 1992,
            w: 102,
            h: 108,
            label: lbl,
            role: UiRole::ActionBtn,
            action: UiAction::TextKeyChar(ch),
        });
        *next_id += 1;
    }
    t.push(UiTarget {
        id: *next_id,
        x: 834,
        y: 1992,
        w: 210,
        h: 108,
        label: "Del",
        role: UiRole::ActionBtn,
        action: UiAction::TextKeyBackspace,
    });
    *next_id += 1;

    t.push(UiTarget {
        id: *next_id,
        x: 36,
        y: 2116,
        w: 168,
        h: 104,
        label: if sym_mode { "ABC" } else { "123/@" },
        role: UiRole::SecondaryCard,
        action: UiAction::TextKeyToggleSymbols,
    });
    *next_id += 1;
    t.push(UiTarget {
        id: *next_id,
        x: 216,
        y: 2116,
        w: 164,
        h: 104,
        label: "Clear",
        role: UiRole::SecondaryCard,
        action: UiAction::TextKeyClear,
    });
    *next_id += 1;
    t.push(UiTarget {
        id: *next_id,
        x: 392,
        y: 2116,
        w: 340,
        h: 104,
        label: "Space",
        role: UiRole::ActionBtn,
        action: UiAction::TextKeyChar(b' '),
    });
    *next_id += 1;
    t.push(UiTarget {
        id: *next_id,
        x: 744,
        y: 2116,
        w: 116,
        h: 104,
        label: if sym_mode { "@" } else { "." },
        role: UiRole::ActionBtn,
        action: UiAction::TextKeyChar(if sym_mode { b'@' } else { b'.' }),
    });
    *next_id += 1;
    t.push(UiTarget {
        id: *next_id,
        x: 872,
        y: 2116,
        w: 172,
        h: 104,
        label: "Done",
        role: UiRole::PrimaryCard,
        action: UiAction::TextKeyDone,
    });
    *next_id += 1;
}

/// Static layout snapshot for default state on a given `ShellScreen`.
pub fn screen_layout_targets(screen: ShellScreen) -> TargetList {
    let mut tmp = IndosShellState::new();
    tmp.screen = screen;
    layout_targets(&tmp)
}

pub fn hit_test_targets(targets: &[UiTarget], px: u32, py: u32) -> Option<usize> {
    for (idx, t) in targets.iter().enumerate() {
        if t.contains(px, py) {
            return Some(idx);
        }
    }
    None
}

fn target_dirty_rect(t: UiTarget) -> DirtyRect {
    DirtyRect {
        x: (t.x as usize).saturating_sub(4),
        y: (t.y as usize).saturating_sub(4),
        w: (t.w as usize).saturating_add(8),
        h: (t.h as usize).saturating_add(10),
    }
}

fn reticle_dirty_rect(px: u32, py: u32) -> DirtyRect {
    let x = px.saturating_sub(32) as usize;
    let y = py.saturating_sub(32) as usize;
    let w = (HANOIP_WIDTH - x).min(64);
    let h = (HANOIP_HEIGHT - y).min(64);
    DirtyRect { x, y, w, h }
}

pub fn execute_ui_action(
    ui: &mut IndosShellState,
    action: UiAction,
    is_real_finger: bool,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    ui.action_ticks = ui.action_ticks.saturating_add(1);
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
            let _ = ui.settings.set_theme(STORE_ALL_CAPS, next_t);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = ui.theme().label();
            ui.full_dirty = true;
        }
        UiAction::SelectTheme(t) => {
            let _ = ui.settings.set_theme(STORE_ALL_CAPS, t);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = ui.theme().label();
            ui.full_dirty = true;
        }
        UiAction::CycleTextScale => {
            let next_s = ui.text_scale().toggle();
            let _ = ui.settings.set_text_scale(STORE_ALL_CAPS, next_s);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = ui.text_scale().label();
            ui.full_dirty = true;
        }
        UiAction::CycleLocale => {
            let next_l = ui.locale().next();
            let _ = ui.settings.set_locale(STORE_ALL_CAPS, next_l);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = ui.locale().name();
            ui.full_dirty = true;
        }
        UiAction::CycleTimezone => {
            let next_tz = ui.settings.timezone().next();
            let _ = ui.settings.set_timezone(STORE_ALL_CAPS, next_tz);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = next_tz.label();
            ui.full_dirty = true;
        }
        UiAction::ToggleClock24h => {
            let next_24h = !ui.settings.clock_24h();
            let _ = ui.settings.set_clock_24h(STORE_ALL_CAPS, next_24h);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = if next_24h { "24-hour clock" } else { "12-hour clock" };
            ui.full_dirty = true;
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
            ui.full_dirty = true;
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
                let _ = ui.settings.set_reticle_mode(STORE_ALL_CAPS, next_r);
                ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                ui.status_banner = ui.reticle_mode().label();
                ui.full_dirty = true;
            }
        }
        UiAction::ToggleReducedMotion => {
            let next_m = !ui.reduced_motion();
            let _ = ui.settings.set_reduced_motion(STORE_ALL_CAPS, next_m);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = if next_m {
                "Reduced motion enabled"
            } else {
                "Standard 220ms animations"
            };
            ui.full_dirty = true;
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
            let _ = ui.settings.set_high_contrast(STORE_ALL_CAPS, next_hc);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = if next_hc {
                "High contrast enabled"
            } else {
                "Standard palette contrast"
            };
            ui.full_dirty = true;
        }
        UiAction::CycleMagnifier => {
            if !ui.is_scope_enforced(ConsentScope::DisplayOverlay) {
                ui.status_banner = "Magnifier blocked (overlay consent revoked)";
                ui.full_dirty = true;
            } else {
                let next_z = next_zoom_preset(ui.settings.magnifier_percent());
                let _ = ui.settings.set_magnifier_percent(STORE_ALL_CAPS, next_z);
                ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                ui.a11y_scanner.pan_focus_x = ui.pointer_x;
                ui.a11y_scanner.pan_focus_y = ui.pointer_y;
                ui.status_banner = match next_z {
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
                ui.full_dirty = true;
            }
        }
        UiAction::ToggleSwitchAccess => {
            let next_sw = !ui.settings.switch_scan_enabled();
            let _ = ui.settings.set_switch_scan(STORE_ALL_CAPS, next_sw);
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            if next_sw {
                ui.pointer_k58 = true;
            }
            ui.status_banner = if next_sw {
                "Switch access scanning active"
            } else {
                "Switch access paused"
            };
            ui.full_dirty = true;
        }
        UiAction::ToggleConsent(scope) => {
            ui.sync_security_baseline();
            let mut candidate = ui.settings;
            if let Ok(granted) = candidate.toggle_consent(STORE_ALL_CAPS, scope, ui.clock_sec) {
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
        UiAction::ResetSettingsDefaults => {
            ui.sync_security_baseline();
            let preserve_ais_kill = ui.notifications.ais_mode == AisSafetyMode::Killed
                || !ui.settings.is_consent_granted(ConsentScope::AisAdvisory);
            let mut candidate = ui.settings;
            if candidate
                .restore_defaults_preserving_ais_kill(STORE_ALL_CAPS, preserve_ais_kill, ui.clock_sec)
                .is_ok()
            {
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
                ui.settings = candidate;
                if sec.broker_active {
                    ui.notifications.ais_mode = sec.effective_ais_mode;
                    let _ = ui.settings.set_consent(
                        STORE_ALL_CAPS,
                        ConsentScope::AisAdvisory,
                        sec.effective_ais_advisory,
                        ui.clock_sec,
                    );
                } else {
                    ui.notifications.ais_mode = if preserve_ais_kill {
                        AisSafetyMode::Killed
                    } else {
                        AisSafetyMode::Active
                    };
                }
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
            ui.full_dirty = true;
        }
        UiAction::RestartDevice => {
            ui.pending_power_action = Some(true);
            ui.status_banner = "Syncing IndFS & restarting...";
            ui.full_dirty = true;
        }
        UiAction::ShutdownDevice => {
            ui.pending_power_action = Some(false);
            ui.status_banner = "Syncing IndFS & powering off...";
            ui.full_dirty = true;
        }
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
            let _ = ui.notifications.toggle_dnd(CAP_QUICK_SETTINGS_WRITE);
            ui.status_banner = if ui.notifications.dnd_enabled {
                "Do Not Disturb enabled"
            } else {
                "Do Not Disturb off"
            };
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
            ui.sync_security_baseline();
            let target_mode = ui.notifications.ais_mode.next();
            let sec = (ui.security_hooks.sync_ais_mode)(target_mode, false, ui.clock_sec);
            if sec.broker_active && !sec.applied {
                ui.status_banner = if sec.status_message.is_empty() {
                    "AIS policy unchanged (audit/broker full)"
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
            let _ = ui.notifications.set_ais_mode_with_audit(
                commit_mode,
                false,
                ui.clock_sec,
                CAP_QUICK_SETTINGS_WRITE,
                sec.audit_seq,
            );
            let _ = ui.settings.set_consent(
                STORE_ALL_CAPS,
                ConsentScope::AisAdvisory,
                commit_mode != AisSafetyMode::Killed,
                ui.clock_sec,
            );
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            if sec.audit_seq.is_some() {
                ui.last_audit_seq = sec.audit_seq;
            }
            ui.status_banner = match ui.notifications.ais_mode {
                AisSafetyMode::Active => "AIS policy: Active",
                AisSafetyMode::Restricted => "AIS policy: Restricted",
                AisSafetyMode::Killed => "AIS kill switch engaged",
            };
            ui.runtime.record_why(
                ui.clock_sec,
                crate::ui::app_runtime::WhyCategory::Security,
                "AIS Policy",
                ui.status_banner,
                "Updated from Quick Controls",
            );
            ui.full_dirty = true;
        }
        UiAction::ToggleAisKillSwitch => {
            ui.sync_security_baseline();
            let target_mode = if ui.notifications.ais_mode == AisSafetyMode::Killed {
                AisSafetyMode::Active
            } else {
                AisSafetyMode::Killed
            };
            let sec = (ui.security_hooks.sync_ais_mode)(target_mode, true, ui.clock_sec);
            if sec.broker_active && !sec.applied {
                ui.status_banner = if sec.status_message.is_empty() {
                    "AIS kill toggle failed (audit/broker full)"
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
            let _ = ui.notifications.set_ais_mode_with_audit(
                commit_mode,
                true,
                ui.clock_sec,
                CAP_QUICK_SETTINGS_WRITE,
                sec.audit_seq,
            );
            let _ = ui.settings.set_consent(
                STORE_ALL_CAPS,
                ConsentScope::AisAdvisory,
                commit_mode != AisSafetyMode::Killed,
                ui.clock_sec,
            );
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            if sec.audit_seq.is_some() {
                ui.last_audit_seq = sec.audit_seq;
            }
            ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
            ui.status_banner = if ui.notifications.ais_mode == AisSafetyMode::Killed {
                "AIS kill switch active"
            } else {
                "AIS restored to Active"
            };
            ui.runtime.record_why(
                ui.clock_sec,
                crate::ui::app_runtime::WhyCategory::Security,
                "AIS Kill Switch",
                ui.status_banner,
                "Manual hardware/shade kill switch",
            );
            ui.full_dirty = true;
        }
        UiAction::MarkNotifRead(id) => {
            let _ = ui.notifications.mark_read(id);
            ui.status_banner = "Notification marked read";
            ui.full_dirty = true;
        }
        UiAction::DismissNotif(id) => {
            let _ = ui.notifications.dismiss(id);
            ui.status_banner = "Notification dismissed";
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
            let _ = ui.notifications.dismiss_receipt(rid);
            ui.status_banner = "Consent receipt acknowledged";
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
            if let Ok(pinned) = ui.runtime.toggle_pin(APP_ALL_CAPS, slot) {
                ui.status_banner = if pinned { "App pinned in Recents" } else { "App unpinned" };
            }
            ui.full_dirty = true;
        }
        UiAction::SuspendApp(slot) => {
            let _ = ui.runtime.suspend_app(APP_ALL_CAPS, slot, ui.clock_sec);
            ui.status_banner = "App suspended cleanly";
            ui.full_dirty = true;
        }
        UiAction::CloseRecentsTask(slot) => {
            let _ = ui.runtime.terminate_app(APP_ALL_CAPS, slot, ui.clock_sec);
            ui.focus_idx = 0;
            ui.captured_target_idx = None;
            ui.status_banner = "Task closed";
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
            let _ = ui.runtime.notes.append_str(CAP_APP_NOTES_WRITE, txt);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
            ui.status_banner = "Edited note";
            ui.full_dirty = true;
        }
        UiAction::NoteBackspace => {
            let _ = ui.runtime.notes.backspace(CAP_APP_NOTES_WRITE);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
            ui.status_banner = "Character removed";
            ui.full_dirty = true;
        }
        UiAction::NoteClear => {
            let _ = ui.runtime.notes.clear_active(CAP_APP_NOTES_WRITE);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
            ui.status_banner = "Note cleared";
            ui.full_dirty = true;
        }
        UiAction::NoteSave => {
            let _ = ui.runtime.notes.save_active(CAP_APP_NOTES_WRITE);
            ui.persist_dirty_flags |= PERSIST_DIRTY_NOTES;
            ui.status_banner = "Saved with CRC32C";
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
            ui.full_dirty = true;
        }
        UiAction::LauncherSearchBackspace => {
            ui.launcher_pop_char();
            ui.status_banner = "Search updated";
            ui.full_dirty = true;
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
            if let Ok(silent) = ui.settings.toggle_silent_mode(STORE_ALL_CAPS) {
                ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                ui.status_banner = if silent {
                    "Silent mode active (policy saved; WCD9385 codec pending)"
                } else {
                    "Ring policy active (WCD9385 codec pending)"
                };
            }
            ui.full_dirty = true;
        }
        UiAction::StepVolume(delta) => {
            if let Ok(pct) = ui.settings.adjust_volume_percent(STORE_ALL_CAPS, delta as i16) {
                ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                ui.status_banner = if pct == 0 {
                    "Volume 0% (Silent policy; audio driver pending)"
                } else {
                    "Volume policy updated (WCD9385 codec pending)"
                };
            }
            ui.full_dirty = true;
        }
        UiAction::StepBrightness(delta) => {
            if let Ok(pct) = ui.settings.adjust_brightness_percent(STORE_ALL_CAPS, delta as i16) {
                record_brightness_update(ui, pct);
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
                    ContactsView::Editor => ui.contacts.draft_push_byte(ch),
                    ContactsView::List => ui.contacts.search_push_byte(ch),
                    _ => {}
                }
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_push_byte(ch);
            }
            ui.full_dirty = true;
        }
        UiAction::TextKeyBackspace => {
            if ui.screen == ShellScreen::ContactsApp {
                match ui.contacts.view {
                    ContactsView::Editor => ui.contacts.draft_backspace(),
                    ContactsView::List => ui.contacts.search_backspace(),
                    _ => {}
                }
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_backspace();
            }
            ui.full_dirty = true;
        }
        UiAction::TextKeyClear => {
            if ui.screen == ShellScreen::ContactsApp {
                match ui.contacts.view {
                    ContactsView::Editor => ui.contacts.draft_clear_field(),
                    ContactsView::List => ui.contacts.search_clear(),
                    _ => {}
                }
            } else if ui.screen == ShellScreen::Settings
                && ui.settings_category == SettingsCategory::Network
                && ui.wifi.view == WifiView::AddProfile
            {
                ui.wifi.draft_clear_field();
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
            if ui.contacts.export_contact_vcf(id, &mut tmp).is_ok() {
                ui.contacts.view = ContactsView::VcfSheet;
                ui.status_banner = "Exported contact .vcf";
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
                    } else {
                        "Wi-Fi & Network (WCN3990 ICNSS driver; QMI pending)"
                    }
                }
                SettingsCategory::Bluetooth => {
                    if ui.bt_hw_ready {
                        "Bluetooth (WCN3990 H4/HCI ready)"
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
            ui.wifi.request_toggle(ui.wifi_hw_ready, ui.last_mono_ms);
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
        UiAction::WifiDeleteProfile(id) => {
            if ui.wifi.delete_profile(id).is_ok() {
                ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                ui.status_banner = "Forgot Wi-Fi profile & zeroed PSK";
            }
            ui.full_dirty = true;
        }
        UiAction::BtToggleRadio => {
            ui.bluetooth.request_toggle(ui.bt_hw_ready, ui.last_mono_ms);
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
                Ok(_) => ui.status_banner = "LE Active Scan enabled (0x200C)...",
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
        UiAction::BtUnpairDevice(id) => {
            if ui.bluetooth.unpair_device(id).is_ok() {
                ui.persist_dirty_flags |= PERSIST_DIRTY_NETCFG;
                ui.status_banner = "Unpaired Bluetooth device";
            }
            ui.full_dirty = true;
        }
        UiAction::StepStreamVolume(kind, delta) => {
            if let Ok(pct) = ui.settings.adjust_stream_volume(STORE_ALL_CAPS, kind, delta as i16) {
                ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
                ui.status_banner = if pct == 0 {
                    "Stream volume 0% (LPASS/WCD codec pending)"
                } else {
                    "Stream volume saved (LPASS/WCD codec pending)"
                };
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
                    ui.status_banner = "Vibrate mode active (PM6150L @0x5300)";
                }
                Err(StoreError::HardwareDriverPending) => {
                    ui.status_banner = "Vibrate unavailable: PM6150L @5300 SPMI driver pending";
                }
                Err(_) => {}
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
                Err(_) => {}
            }
            ui.full_dirty = true;
        }
    }
}

fn record_brightness_update(ui: &mut IndosShellState, pct: u8) {
    ui.persist_dirty_flags |= PERSIST_DIRTY_SETTINGS;
    ui.status_banner = if pct <= 10 {
        "Brightness pref at 10% floor (BL driver pending)"
    } else if pct >= 100 {
        "Brightness pref at 100% (BL driver pending)"
    } else {
        "Brightness pref saved (10-100%; BL driver pending)"
    };
    ui.full_dirty = true;
}

fn set_brightness_pref(ui: &mut IndosShellState, target_pct: u8) {
    if let Ok(pct) = ui.settings.set_brightness_percent(STORE_ALL_CAPS, target_pct) {
        record_brightness_update(ui, pct);
    }
}

fn apply_brightness_bar_x(ui: &mut IndosShellState, tgt: UiTarget, px: u32) {
    let pad = 16u32;
    let x0 = tgt.x.saturating_add(pad);
    let span = tgt.w.saturating_sub(pad.saturating_mul(2)).max(1);
    let rel = px.clamp(x0, x0.saturating_add(span)).saturating_sub(x0);
    let pct = 10u8 + (((rel * 90) + (span / 2)) / span) as u8;
    set_brightness_pref(ui, pct);
}

fn gesture_drag_distance(ui: &IndosShellState) -> u32 {
    let dx = ui.pointer_x.abs_diff(ui.down_start_x);
    let dy = ui.pointer_y.abs_diff(ui.down_start_y);
    dx.max(dy)
}

fn gesture_feedback_visible(ui: &IndosShellState) -> bool {
    ui.pointer_down
        && !matches!(
            ui.active_gesture,
            ActiveGestureKind::None | ActiveGestureKind::SurfaceControl
        )
        && (ui.gesture_committed || gesture_drag_distance(ui) > TAP_DRAG_SLOP_PX)
}

fn gesture_feedback_rect(kind: ActiveGestureKind, py: u32) -> DirtyRect {
    let cy = (py as usize).clamp(160, NAV_BAR_Y.saturating_sub(120));
    match kind {
        ActiveGestureKind::BottomNav | ActiveGestureKind::PanelDismiss => DirtyRect {
            x: 356,
            y: NAV_BAR_Y.saturating_sub(104),
            w: 368,
            h: 92,
        },
        ActiveGestureKind::EdgeBackLeft => DirtyRect {
            x: 0,
            y: cy.saturating_sub(68),
            w: 88,
            h: 136,
        },
        ActiveGestureKind::EdgeBackRight => DirtyRect {
            x: HANOIP_WIDTH.saturating_sub(88),
            y: cy.saturating_sub(68),
            w: 88,
            h: 136,
        },
        ActiveGestureKind::TopShade => DirtyRect {
            x: 356,
            y: 92,
            w: 368,
            h: 56,
        },
        ActiveGestureKind::None | ActiveGestureKind::SurfaceControl => DirtyRect {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        },
    }
}

fn classify_gesture_on_down(
    ui: &IndosShellState,
    px: u32,
    py: u32,
    cap_tgt: Option<UiTarget>,
) -> ActiveGestureKind {
    let on_touch_canvas = ui.screen == ShellScreen::TouchTest
        && cap_tgt.map_or(false, |t| t.role == UiRole::CanvasSurface);
    let on_slider_bar = cap_tgt.map_or(false, |t| t.action == UiAction::ApplyBrightnessBar);
    let edge_w = if ui.screen == ShellScreen::TouchTest {
        24u32
    } else {
        EDGE_SWIPE_ZONE_PX
    };
    let in_top_zone = py <= (STATUS_BAR_H as u32) + 8;
    let in_content_y = py > (STATUS_BAR_H as u32) + 8 && py < NAV_BAR_Y as u32;
    let in_left_edge = in_content_y && px < edge_w;
    let in_right_edge = in_content_y && px >= (HANOIP_WIDTH as u32).saturating_sub(edge_w);
    let in_bottom_zone = py >= (NAV_BAR_Y as u32).saturating_sub(24);

    if (on_touch_canvas || on_slider_bar)
        && !in_left_edge
        && !in_right_edge
        && !in_bottom_zone
        && !in_top_zone
    {
        return ActiveGestureKind::SurfaceControl;
    }
    if in_top_zone {
        return ActiveGestureKind::TopShade;
    }
    if in_left_edge {
        return ActiveGestureKind::EdgeBackLeft;
    }
    if in_right_edge {
        return ActiveGestureKind::EdgeBackRight;
    }
    if in_bottom_zone {
        return ActiveGestureKind::BottomNav;
    }
    if ui.screen == ShellScreen::QuickSettings && !ui.shade_expanded && py <= 480 {
        return ActiveGestureKind::TopShade;
    }
    if matches!(
        ui.screen,
        ShellScreen::QuickSettings | ShellScreen::Notifications | ShellScreen::Recents
    ) && py >= 480
        && py < (NAV_BAR_Y as u32).saturating_sub(24)
    {
        return ActiveGestureKind::PanelDismiss;
    }
    ActiveGestureKind::None
}

fn update_bottom_hold_state(
    ui: &mut IndosShellState,
    now_mono_ms: u64,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    if !ui.pointer_down || ui.active_gesture != ActiveGestureKind::BottomNav || ui.gesture_committed
    {
        return;
    }
    let dy_neg = ui.down_start_y.saturating_sub(ui.pointer_y);
    if dy_neg < UX_SWIPE_THRESHOLD_PX {
        ui.gesture_hold_start_ms = None;
        return;
    }
    match ui.gesture_hold_start_ms {
        None => {
            ui.gesture_hold_start_ms = Some(now_mono_ms);
            ui.gesture_hold_anchor_x = ui.pointer_x;
            ui.gesture_hold_anchor_y = ui.pointer_y;
            ui.mark_region_dirty(gesture_feedback_rect(ui.active_gesture, ui.pointer_y));
        }
        Some(t0) => {
            let drift = ui
                .pointer_x
                .abs_diff(ui.gesture_hold_anchor_x)
                .max(ui.pointer_y.abs_diff(ui.gesture_hold_anchor_y));
            if drift > TAP_DRAG_SLOP_PX {
                ui.gesture_hold_start_ms = Some(now_mono_ms);
                ui.gesture_hold_anchor_x = ui.pointer_x;
                ui.gesture_hold_anchor_y = ui.pointer_y;
            } else if now_mono_ms.saturating_sub(t0) >= GESTURE_HOLD_RECENTS_MS {
                ui.captured_target_idx = None;
                execute_ui_action(
                    ui,
                    UiAction::OpenScreen(ShellScreen::Recents),
                    ui.pointer_real_finger,
                    on_reprobe_touch,
                );
                // Preserve committed hold state until pointer Up so releasing does not navigate Home.
                ui.active_gesture = ActiveGestureKind::BottomNav;
                ui.gesture_committed = true;
                ui.status_banner = "Recents overview (release finger)";
                ui.full_dirty = true;
            }
        }
    }
}

/// Evaluates stationary hold gestures (e.g. bottom swipe-and-hold -> Recents) on wall/monotonic ticks.
pub fn tick_active_gesture(
    ui: &mut IndosShellState,
    now_mono_ms: u64,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    ui.last_mono_ms = now_mono_ms;
    if !ui.is_scope_enforced(ConsentScope::TouchInput) && !ui.pointer_k58 {
        return;
    }
    update_bottom_hold_state(ui, now_mono_ms, on_reprobe_touch);
}

pub fn handle_pointer_input(
    ui: &mut IndosShellState,
    raw_x: u32,
    raw_y: u32,
    kind: PointerInputKind,
    is_real_finger: bool,
    is_k58: bool,
    on_reprobe_touch: &mut dyn FnMut(),
) {
    // Enforce TouchInput consent (`HIGH-02`): block capacitive/simulated touch when revoked,
    // while keeping physical K58 accessibility button functional so user is never locked out.
    if !is_k58 && !ui.is_scope_enforced(ConsentScope::TouchInput) {
        ui.pointer_down = false;
        ui.captured_target_idx = None;
        ui.active_stroke_open = false;
        ui.reset_active_gesture();
        ui.status_banner = "Touch blocked (consent revoked - use K58)";
        ui.full_dirty = true;
        return;
    }

    let vp = ui.magnifier_viewport();
    let (px, py) = vp.map_physical_to_logical(raw_x, raw_y);

    let prev_px = ui.pointer_x;
    let prev_py = ui.pointer_y;
    let was_feedback_visible = gesture_feedback_visible(ui);
    let prev_gesture_kind = ui.active_gesture;
    let overlay_ok = ui.is_scope_enforced(ConsentScope::DisplayOverlay);
    let reticle_visible =
        overlay_ok && (ui.reticle_mode() == ShellReticleMode::Always || ui.pointer_down || is_k58);
    if reticle_visible && (prev_px != px || prev_py != py) {
        ui.mark_region_dirty(reticle_dirty_rect(prev_px, prev_py).union(reticle_dirty_rect(px, py)));
    }

    ui.pointer_x = px;
    ui.pointer_y = py;
    ui.pointer_real_finger = is_real_finger;
    ui.pointer_k58 = is_k58;

    let targets = layout_targets(ui);
    let t_slice = targets.slice();

    match kind {
        PointerInputKind::Down => {
            ui.pointer_down = true;
            ui.down_start_x = px;
            ui.down_start_y = py;
            ui.gesture_down_ms = ui.last_mono_ms;
            ui.gesture_hold_start_ms = None;
            ui.gesture_hold_anchor_x = px;
            ui.gesture_hold_anchor_y = py;
            ui.gesture_committed = false;
            ui.captured_target_idx = hit_test_targets(t_slice, px, py);

            let cap_tgt = ui.captured_target_idx.map(|i| t_slice[i]);
            ui.active_gesture = classify_gesture_on_down(ui, px, py, cap_tgt);

            if let Some(idx) = ui.captured_target_idx {
                let tgt = t_slice[idx];
                ui.focus_idx = idx;
                ui.mark_region_dirty(target_dirty_rect(tgt));
                if tgt.action == UiAction::ApplyBrightnessBar {
                    ui.active_stroke_open = false;
                    apply_brightness_bar_x(ui, tgt, px);
                } else if ui.screen == ShellScreen::TouchTest && tgt.role == UiRole::CanvasSurface {
                    ui.active_stroke_open = true;
                    ui.record_trace_point(px, py, is_real_finger, false);
                    ui.mark_region_dirty(target_dirty_rect(tgt));
                } else {
                    ui.active_stroke_open = false;
                }
            } else {
                ui.active_stroke_open = false;
            }
            if ui.reticle_mode() == ShellReticleMode::PressOrKey {
                ui.mark_region_dirty(reticle_dirty_rect(px, py));
            }
        }
        PointerInputKind::Move => {
            if !ui.pointer_down {
                return;
            }
            if ui.screen == ShellScreen::TouchTest && ui.active_stroke_open {
                let canvas_tgt = t_slice.iter().find(|t| t.role == UiRole::CanvasSurface).copied();
                if let Some(c) = canvas_tgt {
                    if c.contains(px, py) {
                        ui.record_trace_point(px, py, is_real_finger, true);
                        ui.mark_region_dirty(target_dirty_rect(c));
                        return;
                    }
                }
            }
            let moved_far = gesture_drag_distance(ui) > TAP_DRAG_SLOP_PX;
            if let Some(cap_idx) = ui.captured_target_idx {
                let cap_tgt = t_slice[cap_idx];
                if cap_tgt.action == UiAction::ApplyBrightnessBar
                    && ui.active_gesture == ActiveGestureKind::SurfaceControl
                {
                    apply_brightness_bar_x(ui, cap_tgt, px);
                    return;
                }
                if moved_far
                    && (!cap_tgt.contains(px, py)
                        || !matches!(
                            ui.active_gesture,
                            ActiveGestureKind::None | ActiveGestureKind::SurfaceControl
                        ))
                {
                    ui.captured_target_idx = None;
                    if matches!(ui.active_gesture, ActiveGestureKind::None) {
                        ui.status_banner = "Cancelled";
                    }
                    ui.mark_region_dirty(target_dirty_rect(cap_tgt));
                }
            }

            let now_ms = ui.last_mono_ms;
            update_bottom_hold_state(ui, now_ms, on_reprobe_touch);

            let now_feedback_visible = gesture_feedback_visible(ui);
            if was_feedback_visible || now_feedback_visible {
                let r_prev = gesture_feedback_rect(prev_gesture_kind, prev_py);
                let r_cur = gesture_feedback_rect(ui.active_gesture, py);
                ui.mark_region_dirty(r_prev.union(r_cur));
            }
        }
        PointerInputKind::Cancel => {
            if let Some(cap_idx) = ui.captured_target_idx {
                ui.mark_region_dirty(target_dirty_rect(t_slice[cap_idx]));
            }
            if was_feedback_visible {
                ui.mark_region_dirty(gesture_feedback_rect(prev_gesture_kind, prev_py));
            }
            ui.pointer_down = false;
            ui.captured_target_idx = None;
            ui.active_stroke_open = false;
            ui.reset_active_gesture();
            ui.status_banner = "Touch cancelled";
            ui.mark_region_dirty(reticle_dirty_rect(px, py));
        }
        PointerInputKind::Up => {
            let was_down = ui.pointer_down;
            let gesture_kind = ui.active_gesture;
            let was_committed = ui.gesture_committed;
            let cap_opt = ui.captured_target_idx;

            if was_feedback_visible {
                ui.mark_region_dirty(gesture_feedback_rect(prev_gesture_kind, prev_py));
            }
            ui.pointer_down = false;
            ui.captured_target_idx = None;
            ui.reset_active_gesture();

            if let Some(cap_idx) = cap_opt {
                ui.mark_region_dirty(target_dirty_rect(t_slice[cap_idx]));
            }
            ui.mark_region_dirty(reticle_dirty_rect(px, py));

            if ui.screen == ShellScreen::TouchTest && ui.active_stroke_open {
                ui.active_stroke_open = false;
                let canvas_tgt = t_slice.iter().find(|t| t.role == UiRole::CanvasSurface).copied();
                if let Some(c) = canvas_tgt {
                    if c.contains(px, py) {
                        ui.record_trace_point(px, py, is_real_finger, true);
                        ui.status_banner = "Stroke captured";
                        ui.mark_region_dirty(target_dirty_rect(c));
                        return;
                    }
                }
            }
            ui.active_stroke_open = false;

            if !was_down || was_committed {
                return;
            }

            let dx_pos = px.saturating_sub(ui.down_start_x);
            let dx_neg = ui.down_start_x.saturating_sub(px);
            let dy_pos = py.saturating_sub(ui.down_start_y);
            let dy_neg = ui.down_start_y.saturating_sub(py);
            let dx_abs = px.abs_diff(ui.down_start_x);
            let dy_abs = py.abs_diff(ui.down_start_y);

            match gesture_kind {
                ActiveGestureKind::TopShade => {
                    if dy_pos >= UX_SWIPE_THRESHOLD_PX && dy_pos >= dx_abs {
                        if ui.screen == ShellScreen::QuickSettings {
                            if !ui.shade_expanded {
                                execute_ui_action(
                                    ui,
                                    UiAction::SetShadeExpanded(true),
                                    is_real_finger,
                                    on_reprobe_touch,
                                );
                            } else if ui.notifications.active_tab != ShadeViewTab::QuickControls {
                                execute_ui_action(
                                    ui,
                                    UiAction::SetShadeTab(ShadeViewTab::QuickControls),
                                    is_real_finger,
                                    on_reprobe_touch,
                                );
                            }
                        } else {
                            execute_ui_action(
                                ui,
                                UiAction::OpenScreen(ShellScreen::QuickSettings),
                                is_real_finger,
                                on_reprobe_touch,
                            );
                        }
                        return;
                    }
                }
                ActiveGestureKind::EdgeBackLeft => {
                    if dx_pos >= UX_SWIPE_THRESHOLD_PX && dy_abs < 180 {
                        execute_ui_action(ui, UiAction::NavBack, is_real_finger, on_reprobe_touch);
                        return;
                    }
                }
                ActiveGestureKind::EdgeBackRight => {
                    if dx_neg >= UX_SWIPE_THRESHOLD_PX && dy_abs < 180 {
                        execute_ui_action(ui, UiAction::NavBack, is_real_finger, on_reprobe_touch);
                        return;
                    }
                }
                ActiveGestureKind::BottomNav => {
                    if dy_neg >= UX_SWIPE_THRESHOLD_PX && dy_neg >= dx_abs {
                        execute_ui_action(ui, UiAction::NavHome, is_real_finger, on_reprobe_touch);
                        return;
                    }
                }
                ActiveGestureKind::PanelDismiss => {
                    if dy_neg >= PANEL_DISMISS_THRESHOLD_PX && dy_neg >= dx_abs {
                        if ui.screen == ShellScreen::QuickSettings && ui.shade_expanded {
                            execute_ui_action(
                                ui,
                                UiAction::SetShadeExpanded(false),
                                is_real_finger,
                                on_reprobe_touch,
                            );
                        } else {
                            execute_ui_action(
                                ui,
                                UiAction::NavBack,
                                is_real_finger,
                                on_reprobe_touch,
                            );
                        }
                        return;
                    }
                    if ui.screen == ShellScreen::QuickSettings
                        && !ui.shade_expanded
                        && dy_pos >= UX_SWIPE_THRESHOLD_PX
                        && dy_pos >= dx_abs
                    {
                        execute_ui_action(
                            ui,
                            UiAction::SetShadeExpanded(true),
                            is_real_finger,
                            on_reprobe_touch,
                        );
                        return;
                    }
                }
                ActiveGestureKind::SurfaceControl => {
                    if let Some(cap_idx) = cap_opt {
                        let tgt = t_slice[cap_idx];
                        if tgt.action == UiAction::ApplyBrightnessBar {
                            apply_brightness_bar_x(ui, tgt, px);
                        } else if tgt.role != UiRole::CanvasSurface && tgt.contains(px, py) {
                            execute_ui_action(ui, tgt.action, is_real_finger, on_reprobe_touch);
                        }
                    }
                    return;
                }
                ActiveGestureKind::None => {}
            }

            if let Some(cap_idx) = cap_opt {
                let tgt = t_slice[cap_idx];
                if tgt.contains(px, py) {
                    execute_ui_action(ui, tgt.action, is_real_finger, on_reprobe_touch);
                } else {
                    ui.status_banner = "Released outside";
                }
            }
        }
    }
}

pub fn handle_k58_step(ui: &mut IndosShellState) {
    let targets = layout_targets(ui);
    let t_slice = targets.slice();
    if t_slice.is_empty() {
        return;
    }
    let old_tgt = t_slice[ui.focus_idx % t_slice.len()];
    ui.focus_idx = (ui.focus_idx + 1) % t_slice.len();
    let new_tgt = t_slice[ui.focus_idx];
    let (cx, cy) = new_tgt.center();
    ui.pointer_x = cx;
    ui.pointer_y = cy;
    ui.pointer_k58 = true;
    ui.status_banner = new_tgt.label;
    let tree = build_semantic_tree(ui, t_slice);
    ui.a11y_scanner.step_count = ui.a11y_scanner.step_count.saturating_add(1);
    ui.a11y_scanner.update_announcement(&tree, ui.focus_idx);
    if ui.settings.magnifier_percent() > 100 {
        ui.full_dirty = true;
    } else {
        ui.mark_region_dirty(target_dirty_rect(old_tgt).union(target_dirty_rect(new_tgt)));
        ui.mark_region_dirty(reticle_dirty_rect(cx, cy));
    }
}

pub fn handle_k58_activate(ui: &mut IndosShellState, on_reprobe_touch: &mut dyn FnMut()) {
    let targets = layout_targets(ui);
    let t_slice = targets.slice();
    if t_slice.is_empty() {
        return;
    }
    let tgt = t_slice[ui.focus_idx % t_slice.len()];
    ui.pointer_k58 = true;
    ui.a11y_scanner.activation_count = ui.a11y_scanner.activation_count.saturating_add(1);
    execute_ui_action(ui, tgt.action, false, on_reprobe_touch);
}

pub fn evaluate_shell_refresh(
    ui: &mut IndosShellState,
    first_frame: bool,
    timer_changed: bool,
    second_changed: bool,
    diag_changed: bool,
) -> ShellRefreshKind {
    let diag_live = ui.screen == ShellScreen::HardwareDiagnostics && second_changed && diag_changed;
    let clock_live = ui.screen == ShellScreen::ClockApp
        && (second_changed || ui.clock_app.stopwatch.running || ui.clock_app.timer.running);
    if first_frame
        || ui.full_dirty
        || timer_changed
        || diag_live
        || clock_live
        || (ui.settings.magnifier_percent() > 100 && ui.dirty_rect.is_some())
    {
        ui.full_dirty = false;
        ui.dirty_rect = None;
        return ShellRefreshKind::FullFrame;
    }
    if ui.transition_frames > 0 {
        ui.transition_frames = 0;
        ui.mark_region_dirty(DirtyRect {
            x: SCREEN_MARGIN_X,
            y: MAIN_CANVAS_Y + 8,
            w: 140,
            h: 12,
        });
    }
    if second_changed {
        if ui.screen == ShellScreen::Home {
            // Update Home Hero Clock & Calendar Plaque band cleanly every second
            ui.mark_region_dirty(DirtyRect {
                x: SCREEN_MARGIN_X,
                y: 96,
                w: CONTENT_W,
                h: 256,
            });
        } else {
            ui.mark_region_dirty(DirtyRect::STATUS_BAR);
        }
    }
    if let Some(r) = ui.dirty_rect.take() {
        ShellRefreshKind::Region(r)
    } else {
        ShellRefreshKind::None
    }
}

fn render_screen_title<S: PixelSurface + ?Sized>(
    surf: &mut S,
    title: &str,
    subtitle: Option<&str>,
    ui: &IndosShellState,
    pal: &ThemePalette,
) {
    // Subtle calm saffron progress notch if transitioning cleanly into view
    if ui.transition_frames > 0 {
        fill_rounded_rect(surf, SCREEN_MARGIN_X, MAIN_CANVAS_Y + 12, 56, 6, 3, pal.saffron);
    }
    draw_string_aa(
        surf,
        SCREEN_MARGIN_X + 4,
        112,
        title,
        pal.text0,
        pal.base0,
        ui.text_scale().heading_scale(),
    );
    if let Some(sub) = subtitle {
        draw_string_aa(surf, SCREEN_MARGIN_X + 6, 184, sub, pal.text1, pal.base0, 2);
    }
}

const fn app_slot_icon(slot: AppSlot) -> AppIconKind {
    match slot {
        AppSlot::Notes => AppIconKind::Notes,
        AppSlot::WhyExplorer => AppIconKind::WhyExplorer,
        AppSlot::TouchStudio => AppIconKind::TouchLab,
        AppSlot::DisplayLab => AppIconKind::DisplayLab,
        AppSlot::Notifications => AppIconKind::Notifications,
        AppSlot::Settings => AppIconKind::Settings,
        AppSlot::AboutDevice => AppIconKind::AboutIndOs,
        AppSlot::Diagnostics => AppIconKind::Diagnostics,
        AppSlot::Clock => AppIconKind::Clock,
        AppSlot::Calculator => AppIconKind::Calculator,
        AppSlot::Calendar => AppIconKind::Calendar,
        AppSlot::Contacts => AppIconKind::Contacts,
    }
}

fn month_short(month: u8) -> &'static str {
    match month {
        1 => "JAN", 2 => "FEB", 3 => "MAR", 4 => "APR",
        5 => "MAY", 6 => "JUN", 7 => "JUL", 8 => "AUG",
        9 => "SEP", 10 => "OCT", 11 => "NOV", 12 => "DEC",
        _ => "---",
    }
}

fn format_day_2digits(day: u8, buf: &mut [u8; 4]) -> &str {
    let d = day.clamp(1, 99);
    if d >= 10 {
        buf[0] = b'0' + (d / 10);
        buf[1] = b'0' + (d % 10);
        core::str::from_utf8(&buf[..2]).unwrap_or("01")
    } else {
        buf[0] = b'0' + d;
        core::str::from_utf8(&buf[..1]).unwrap_or("1")
    }
}

fn truncate_ascii_preview<'a>(src: &str, max_bytes: usize, buf: &'a mut [u8; 44]) -> &'a str {
    let cap = max_bytes.min(buf.len());
    let mut len = 0usize;
    let bytes = src.as_bytes();
    for &b in bytes.iter() {
        let ch = if b >= 0x20 && b < 0x7F { b } else { b' ' };
        if len + 3 >= cap && bytes.len() > cap {
            buf[len] = b'.';
            buf[len + 1] = b'.';
            buf[len + 2] = b'.';
            len += 3;
            break;
        }
        if len >= cap {
            break;
        }
        buf[len] = ch;
        len += 1;
    }
    core::str::from_utf8(&buf[..len]).unwrap_or("")
}

/// Home Screen (`Sprint 4`): Architectural Warm Ivory & Cobalt Consumer Shell.
fn render_home_screen<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
    let tz: TimezoneId = ui.settings.timezone();
    let tz_off = tz.offset_sec();
    let is_24h = ui.settings.clock_24h();

    // 1. Editorial Hero Clock zone (`targets[4]`)
    if let Some(&t_clk) = targets.get(4) {
        let p_clk = cap == Some(4);
        let f_clk = k_focus == Some(4);
        let clk_bg = if p_clk { pal.accent_soft } else { pal.wallpaper_arc };
        fill_rounded_rect(
            surf,
            t_clk.x as usize,
            t_clk.y as usize,
            t_clk.w as usize,
            t_clk.h as usize,
            RADIUS_XL,
            clk_bg,
        );
        if p_clk || f_clk {
            draw_rounded_ring(
                surf,
                t_clk.x as usize,
                t_clk.y as usize,
                t_clk.w as usize,
                t_clk.h as usize,
                RADIUS_XL,
                3,
                pal.border_focus,
            );
        }
        // Signature vertical cobalt accent bar
        fill_rounded_rect(surf, t_clk.x as usize + 22, t_clk.y as usize + 34, 8, 188, 4, pal.accent);

        // Clean active consumer eyebrow caption (Timer / Stopwatch / Timezone)
        if ui.clock_app.timer.expired {
            draw_pill_badge(surf, t_clk.x as usize + 50, t_clk.y as usize + 26, 40, "Timer Finished!", pal.alert, pal.on_accent, 2);
        } else if ui.clock_app.timer.running {
            draw_pill_badge(surf, t_clk.x as usize + 50, t_clk.y as usize + 26, 40, "Timer Active", pal.saffron_soft, pal.saffron, 2);
        } else if ui.clock_app.stopwatch.running {
            draw_pill_badge(surf, t_clk.x as usize + 50, t_clk.y as usize + 26, 40, "Stopwatch Running", pal.accent_soft, pal.accent, 2);
        } else {
            draw_string_aa(surf, t_clk.x as usize + 52, t_clk.y as usize + 30, tz.label(), pal.text1, clk_bg, 2);
        }

        if wall_src.is_valid_wall_clock() {
            let dt = DateTime::from_unix_sec(wall_epoch, tz_off);
            let mut clk_buf = [0u8; 12];
            let clk = format_time_hhmm(dt, is_24h, false, &mut clk_buf);
            let digits_w = draw_hero_digits(
                surf,
                t_clk.x as usize + 52,
                t_clk.y as usize + 80,
                114,
                64,
                16,
                18,
                clk,
                pal.text0,
                pal.saffron,
            );
            if !is_24h {
                let ampm = if dt.hour < 12 { "AM" } else { "PM" };
                draw_pill_badge(
                    surf,
                    (t_clk.x as usize + 66 + digits_w).min(t_clk.x as usize + t_clk.w as usize - 96),
                    t_clk.y as usize + 96,
                    42,
                    ampm,
                    pal.accent_soft,
                    pal.accent,
                    2,
                );
            }
            let mut date_buf = [0u8; 48];
            let date_str = format_date_and_tz(dt, tz, &mut date_buf);
            draw_string_aa(surf, t_clk.x as usize + 52, t_clk.y as usize + 206, date_str, pal.text1, clk_bg, 2);
        } else {
            let _ = draw_hero_digits(
                surf,
                t_clk.x as usize + 52,
                t_clk.y as usize + 80,
                114,
                64,
                16,
                18,
                "--:--",
                pal.text1,
                pal.warn,
            );
            draw_string_aa(
                surf,
                t_clk.x as usize + 52,
                t_clk.y as usize + 206,
                "Time unset  -  Tap to set clock",
                pal.warn,
                clk_bg,
                2,
            );
        }
    }

    // 2. Today Calendar Plaque (`targets[5]`)
    let plaque_date = if wall_src.is_valid_wall_clock() {
        CivilDate::from_utc_epoch(wall_epoch, tz_off)
    } else {
        ui.calendar.selected_date
    };
    let mut day_indices = [0usize; MAX_CAL_EVENTS];
    let today_ev_cnt = ui.calendar.events_for_date(plaque_date, tz_off, &mut day_indices);

    if let Some(&t_cal) = targets.get(5) {
        let p_cal = cap == Some(5);
        let f_cal = k_focus == Some(5);
        let c_bg = if p_cal { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, t_cal.x as usize, t_cal.y as usize, t_cal.w as usize, t_cal.h as usize, RADIUS_XL, pal.base1, p_cal, f_cal, pal);
        draw_string_aa(surf, t_cal.x as usize + 28, t_cal.y as usize + 26, plaque_date.weekday_short(), pal.saffron, c_bg, 2);
        let mon_str = month_short(plaque_date.month);
        let mw = measure_str_px(mon_str, 2);
        draw_string_aa(surf, t_cal.x as usize + t_cal.w as usize - 28 - mw, t_cal.y as usize + 26, mon_str, pal.text1, c_bg, 2);

        let mut d_buf = [0u8; 4];
        let day_str = format_day_2digits(plaque_date.day, &mut d_buf);
        let _ = draw_hero_digits(surf, t_cal.x as usize + 32, t_cal.y as usize + 76, 86, 46, 12, 12, day_str, pal.accent, pal.saffron);

        let mut ev_buf = [0u8; 40];
        let (ev_lbl, pill_bg, pill_fg) = if today_ev_cnt == 0 {
            ("Free today", pal.surface_alt, pal.text1)
        } else if today_ev_cnt == 1 {
            ("1 event", pal.accent_soft, pal.accent)
        } else {
            (format_count_label("", today_ev_cnt, " events", &mut ev_buf), pal.accent_soft, pal.accent)
        };
        draw_pill_badge(surf, t_cal.x as usize + 24, t_cal.y as usize + 188, 42, ev_lbl, pill_bg, pill_fg, 2);
    }

    // 3. Today's Schedule / Up Next Card (`targets[6]`)
    if let Some(&t_ag) = targets.get(6) {
        let p_ag = cap == Some(6);
        let f_ag = k_focus == Some(6);
        let ag_bg = if p_ag { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, t_ag.x as usize, t_ag.y as usize, t_ag.w as usize, t_ag.h as usize, RADIUS_L, pal.base1, p_ag, f_ag, pal);
        fill_rounded_rect(surf, t_ag.x as usize + 24, t_ag.y as usize + 28, 8, t_ag.h as usize - 56, 4, pal.accent);
        draw_string_aa(surf, t_ag.x as usize + 50, t_ag.y as usize + 26, "Today's Schedule", pal.text0, ag_bg, sc);
        draw_icon(surf, t_ag.x as usize + t_ag.w as usize - 56, t_ag.y as usize + 32, 26, IconKind::ChevronRight, pal.accent);

        if today_ev_cnt == 0 {
            draw_string_aa(surf, t_ag.x as usize + 50, t_ag.y as usize + 96, "Nothing scheduled today", pal.text1, ag_bg, 2);
            let total_ev = ui.calendar.active_count();
            if total_ev > 0 {
                let mut ub = [0u8; 40];
                let u_lbl = format_count_label("", total_ev, " event(s) in Calendar  -  Tap to view", &mut ub);
                draw_string_aa(surf, t_ag.x as usize + 50, t_ag.y as usize + 144, u_lbl, pal.accent, ag_bg, 2);
            } else {
                draw_string_aa(surf, t_ag.x as usize + 50, t_ag.y as usize + 144, "Tap to plan events or check upcoming dates in Calendar", pal.text1, ag_bg, 2);
            }
        } else {
            let show = today_ev_cnt.min(2);
            for i in 0..show {
                let ev = &ui.calendar.events[day_indices[i]];
                let ry = t_ag.y as usize + 84 + i * 74;
                let mut hm_buf = [0u8; 8];
                let hm = format_local_hm(ev.start_utc_sec, tz_off, &mut hm_buf);
                let bw = draw_pill_badge(surf, t_ag.x as usize + 50, ry, 44, hm, pal.accent_soft, pal.accent, 2);
                let mut tbuf = [0u8; 44];
                let title_pv = truncate_ascii_preview(ev.title_str(), 26, &mut tbuf);
                draw_string_aa(surf, t_ag.x as usize + 66 + bw, ry + 6, title_pv, pal.text0, ag_bg, 2);
                let loc = ev.location_str();
                if !loc.is_empty() {
                    let mut lbuf = [0u8; 44];
                    let loc_pv = truncate_ascii_preview(loc, 14, &mut lbuf);
                    let lw = measure_str_px(loc_pv, 2);
                    draw_string_aa(surf, t_ag.x as usize + t_ag.w as usize - 36 - lw, ry + 6, loc_pv, pal.text1, ag_bg, 2);
                }
            }
        }
    }

    // 4. Bento Dual Glance — Quick Note (`targets[7]`) & Quick Controls (`targets[8]`)
    if let Some(&w_note) = targets.get(7) {
        let p_n = cap == Some(7);
        let bg = if p_n { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, w_note.x as usize, w_note.y as usize, w_note.w as usize, w_note.h as usize, RADIUS_L, pal.base1, p_n, k_focus == Some(7), pal);
        let nx = w_note.x as usize + 28;
        let ny = w_note.y as usize + 26;
        draw_app_icon(surf, nx, ny, 50, AppIconKind::Notes, pal);
        draw_string_aa(surf, nx + 66, ny + 8, "Notes", pal.text0, bg, sc);
        let doc = ui.runtime.notes.active();
        draw_string_aa(surf, nx, ny + 74, doc.title, pal.accent, bg, 2);
        let mut pbuf = [0u8; 44];
        let preview = if doc.text().is_empty() {
            "Tap to jot down a note"
        } else {
            truncate_ascii_preview(doc.text(), 24, &mut pbuf)
        };
        draw_string_aa(surf, nx, ny + 114, preview, pal.text1, bg, 2);
    }

    if let Some(&w_quick) = targets.get(8) {
        let p_q = cap == Some(8);
        let bg = if p_q { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, w_quick.x as usize, w_quick.y as usize, w_quick.w as usize, w_quick.h as usize, RADIUS_L, pal.base1, p_q, k_focus == Some(8), pal);
        let qx = w_quick.x as usize + 28;
        let qy = w_quick.y as usize + 26;
        fill_rounded_rect(surf, qx, qy, 50, 50, 16, pal.accent_soft);
        draw_icon(surf, qx + 11, qy + 11, 28, IconKind::QuickSliders, pal.accent);
        draw_string_aa(surf, qx + 66, qy + 8, "Quick Controls", pal.text0, bg, sc);
        let line1 = if ui.notifications.ais_mode == AisSafetyMode::Killed {
            "AI Off  -  Tap to restore"
        } else if ui.notifications.dnd_enabled {
            "Do Not Disturb Active"
        } else if ui.settings.silent_mode() {
            "Silent Mode  -  Ring Off"
        } else {
            "Ring Policy & Controls Ready"
        };
        draw_string_aa(surf, qx, qy + 74, line1, pal.text1, bg, 2);
        let mut nbuf = [0u8; 40];
        let line2 = if ui.notifications.unread_visible_count() > 0 {
            format_count_label("", ui.notifications.unread_visible_count(), " unread alerts", &mut nbuf)
        } else {
            "Swipe down or tap Control Center"
        };
        draw_string_aa(surf, qx, qy + 114, line2, pal.accent, bg, 2);
    }

    // 5. Universal App Search Capsule (`targets[9]`)
    if let Some(&t_srch) = targets.get(9) {
        let p_s = cap == Some(9);
        let bg = if p_s { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, t_srch.x as usize, t_srch.y as usize, t_srch.w as usize, t_srch.h as usize, 32, pal.base1, p_s, k_focus == Some(9), pal);
        fill_rounded_rect(surf, t_srch.x as usize + 22, t_srch.y as usize + 22, 60, 60, 30, pal.accent_soft);
        draw_icon(surf, t_srch.x as usize + 36, t_srch.y as usize + 36, 32, IconKind::Search, pal.accent);
        draw_string_aa(surf, t_srch.x as usize + 102, t_srch.y as usize + 36, "Search apps, notes & settings...", pal.text1, bg, 2);
        draw_pill_badge(surf, t_srch.x as usize + t_srch.w as usize - 168, t_srch.y as usize + 30, 44, "Apps", pal.surface_alt, pal.accent, 2);
    }

    // 6. Pinned Everyday Essentials (`targets[10..=13]`)
    draw_string_aa(surf, SCREEN_MARGIN_X + 6, 1044, "Pinned Apps", pal.text1, pal.base0, 2);
    surf.fill_rect(SCREEN_MARGIN_X + 6, 1082, CONTENT_W - 12, 1, pal.border_subtle);

    let pinned_icons = [
        (AppIconKind::Notes, "Notes"),
        (AppIconKind::Notifications, "Notifications"),
        (AppIconKind::Contacts, "Contacts"),
        (AppIconKind::Settings, "Settings"),
    ];
    for (slot, &(ic, lbl)) in pinned_icons.iter().enumerate() {
        let idx = 10 + slot;
        let Some(&t) = targets.get(idx) else {
            continue;
        };
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx);
        if pressed || focused {
            fill_rounded_rect(surf, t.x as usize + 8, t.y as usize + 8, t.w as usize - 16, t.h as usize - 16, RADIUS_L, pal.accent_soft);
        }
        let icon_x = t.x as usize + (t.w as usize - 128) / 2;
        let icon_y = t.y as usize + 18;
        draw_app_icon(surf, icon_x, icon_y, 128, ic, pal);
        if slot == 1 {
            let unread = ui.notifications.unread_visible_count();
            if unread > 0 {
                let mut nb = [0u8; 40];
                let badge = format_count_label("", unread, "", &mut nb);
                draw_pill_badge(surf, icon_x + 92, icon_y - 4, 36, badge, pal.saffron, pal.on_accent, 2);
            }
        }
        draw_string_centered_aa(surf, t.x as usize, icon_y + 140, t.w as usize, 48, lbl, pal.text0, if pressed { pal.accent_soft } else { pal.base0 }, 2);
    }

    // 7. Personalization Swatch & Recent Tasks Row (`targets[14..=15]`)
    if let Some(&w_theme) = targets.get(14) {
        let p_t = cap == Some(14);
        let bg = if p_t { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, w_theme.x as usize, w_theme.y as usize, w_theme.w as usize, w_theme.h as usize, RADIUS_L, pal.base1, p_t, k_focus == Some(14), pal);
        let tx = w_theme.x as usize + 28;
        let ty = w_theme.y as usize + 26;
        fill_rounded_rect(surf, tx, ty, 32, 32, 16, pal.accent);
        fill_rounded_rect(surf, tx + 22, ty, 32, 32, 16, pal.saffron);
        fill_rounded_rect(surf, tx + 44, ty, 32, 32, 16, pal.surface_alt);
        draw_string_aa(surf, tx, ty + 48, "Appearance", pal.text0, bg, sc);
        draw_string_aa(surf, tx, ty + 96, ui.theme().label(), pal.text1, bg, 2);
    }

    if let Some(&w_rec) = targets.get(15) {
        let p_r = cap == Some(15);
        let bg = if p_r { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, w_rec.x as usize, w_rec.y as usize, w_rec.w as usize, w_rec.h as usize, RADIUS_L, pal.base1, p_r, k_focus == Some(15), pal);
        let rx = w_rec.x as usize + 28;
        let ry = w_rec.y as usize + 26;
        draw_app_icon(surf, rx, ry, 42, AppIconKind::Recents, pal);
        let rcnt = ui.runtime.recents_count();
        let mut rbuf = [0u8; 40];
        let rsub = if rcnt == 0 {
            "No open background apps"
        } else if rcnt == 1 {
            "1 open app  -  Tap to switch"
        } else {
            format_count_label("", rcnt, " open apps  -  Switch", &mut rbuf)
        };
        draw_string_aa(surf, rx, ry + 54, "Recent Apps", pal.text0, bg, sc);
        draw_string_aa(surf, rx, ry + 102, rsub, pal.text1, bg, 2);
    }

    // 8. Quiet Privacy & Storage Overview Strip (`targets[16]`)
    if let Some(&w_priv) = targets.get(16) {
        let p_p = cap == Some(16);
        let bg = if p_p { pal.accent_soft } else { pal.surface_alt };
        fill_rounded_rect(surf, w_priv.x as usize, w_priv.y as usize, w_priv.w as usize, w_priv.h as usize, RADIUS_L, bg);
        if p_p || k_focus == Some(16) {
            draw_rounded_ring(surf, w_priv.x as usize, w_priv.y as usize, w_priv.w as usize, w_priv.h as usize, RADIUS_L, 3, pal.border_focus);
        }
        fill_rounded_rect(surf, w_priv.x as usize + 24, w_priv.y as usize + 36, 68, 68, 22, pal.base1);
        draw_icon(surf, w_priv.x as usize + 38, w_priv.y as usize + 50, 40, IconKind::Shield, pal.accent);
        let p_title = if ui.notifications.ais_mode == AisSafetyMode::Killed {
            "AI Safety Switch Engaged"
        } else {
            "On-Device Privacy Active"
        };
        let p_sub = match ui.settings.persistence_posture() {
            PersistencePosture::IndFsPersistent => "Settings & events saved to IndFS storage",
            PersistencePosture::RamOnlyGuarded => "Running in session memory  -  Manage privacy",
        };
        draw_string_aa(surf, w_priv.x as usize + 114, w_priv.y as usize + 30, p_title, pal.text0, bg, 2);
        draw_string_aa(surf, w_priv.x as usize + 114, w_priv.y as usize + 74, p_sub, pal.text1, bg, 2);
        draw_icon(surf, w_priv.x as usize + w_priv.w as usize - 54, w_priv.y as usize + 56, 26, IconKind::ChevronRight, pal.text1);
    }

    // Subtle gesture hint strip gently bridging Home cards to floating Dock
    draw_string_centered_aa(surf, 140, 1906, 800, 36, "Swipe bottom for Home  -  Hold for Recents", pal.text1, pal.base0, 2);

    // 9. Floating Consumer Dock Capsule (`targets[17..=20]`, pure consumer apps + Launcher)
    draw_elevated_card(surf, 36, 1968, 1008, 244, 40, pal.base1, false, false, pal);
    let dock_icons = [
        (AppIconKind::Calendar, "Calendar"),
        (AppIconKind::Clock, "Clock"),
        (AppIconKind::Calculator, "Calculator"),
        (AppIconKind::AllApps, "All Apps"),
    ];
    for (slot, &(ic, lbl)) in dock_icons.iter().enumerate() {
        let idx = 17 + slot;
        let Some(&t) = targets.get(idx) else {
            continue;
        };
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx);
        if pressed || focused {
            fill_rounded_rect(surf, t.x as usize + 10, t.y as usize + 8, t.w as usize - 20, t.h as usize - 16, RADIUS_L, pal.accent_soft);
        }
        let icon_x = t.x as usize + (t.w as usize - 108) / 2;
        let icon_y = t.y as usize + 18;
        draw_app_icon(surf, icon_x, icon_y, 108, ic, pal);
        draw_string_centered_aa(surf, t.x as usize, icon_y + 120, t.w as usize, 42, lbl, pal.text0, if pressed { pal.accent_soft } else { pal.base1 }, 2);
    }

    // Only surface brief status pill below dock when an urgent system notice is active
    if ui.status_banner != "Welcome to Ind OS"
        && ui.status_banner != "Home"
        && ui.status_banner != "Ind OS"
        && (ui.status_banner.contains("blocked")
            || ui.status_banner.contains("Timer")
            || ui.status_banner.contains("reminder"))
    {
        draw_pill_badge(surf, 240, 2236, 44, ui.status_banner, pal.saffron_soft, pal.saffron, 2);
    }
}

fn find_target_by_action(targets: &[UiTarget], action: UiAction) -> Option<(usize, UiTarget)> {
    for (i, &t) in targets.iter().enumerate() {
        if t.action == action {
            return Some((i, t));
        }
    }
    None
}

fn format_count_label<'a>(prefix: &str, count: usize, suffix: &str, buf: &'a mut [u8; 40]) -> &'a str {
    let mut num_buf = [0u8; 20];
    let num_s = format_u64_buf(count as u64, &mut num_buf);
    let mut len = 0usize;
    for s in [prefix, num_s, suffix] {
        for &b in s.as_bytes() {
            if len < buf.len() {
                buf[len] = b;
                len += 1;
            }
        }
    }
    core::str::from_utf8(&buf[..len]).unwrap_or("")
}

fn find_launcher_body_target(targets: &[UiTarget], action: UiAction) -> Option<(usize, UiTarget)> {
    for (i, &t) in targets.iter().enumerate() {
        if t.y >= 410 && t.y < 1700 && t.action == action {
            return Some((i, t));
        }
    }
    None
}

fn render_launcher_tile<S: PixelSurface + ?Sized>(
    surf: &mut S,
    entry: &LauncherAppEntry,
    t: UiTarget,
    pressed: bool,
    focused: bool,
    bg_parent: u32,
    icon_sz: usize,
    ui: &IndosShellState,
    pal: &ThemePalette,
) {
    if pressed || focused {
        fill_rounded_rect(surf, t.x as usize + 6, t.y as usize + 6, t.w as usize - 12, t.h as usize - 12, RADIUS_L, pal.accent_soft);
    }
    let ix = t.x as usize + (t.w as usize).saturating_sub(icon_sz) / 2;
    let iy = t.y as usize + 16;
    draw_app_icon(surf, ix, iy, icon_sz, entry.icon, pal);
    if entry.icon == AppIconKind::Notifications {
        let unread = ui.notifications.unread_visible_count();
        if unread > 0 {
            let mut nb = [0u8; 40];
            let badge = format_count_label("", unread, "", &mut nb);
            draw_pill_badge(surf, ix + icon_sz.saturating_sub(34), iy.saturating_sub(4), 34, badge, pal.saffron, pal.on_accent, 2);
        }
    } else if entry.icon == AppIconKind::Recents {
        let rcnt = ui.runtime.recents_count();
        if rcnt > 0 {
            let mut rb = [0u8; 40];
            let badge = format_count_label("", rcnt, "", &mut rb);
            draw_pill_badge(surf, ix + icon_sz.saturating_sub(34), iy.saturating_sub(4), 34, badge, pal.accent, pal.on_accent, 2);
        }
    }
    draw_string_centered_aa(
        surf,
        t.x as usize,
        iy + icon_sz + 14,
        t.w as usize,
        44,
        t.label,
        pal.text0,
        if pressed { pal.accent_soft } else { bg_parent },
        2,
    );
}

fn render_app_launcher<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale().min(3);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    let mut matched = [0usize; LAUNCHER_CATALOG_LEN];
    let m_cnt = filter_launcher_catalog(
        ui.launcher_category,
        ui.launcher_query_str(),
        &mut matched,
    );
    let mut sub_buf = [0u8; 40];
    let sub = if ui.launcher_query_len > 0 || ui.launcher_category != LauncherCategory::All {
        format_count_label("", m_cnt, " matching items", &mut sub_buf)
    } else {
        "Everyday apps, system & utilities"
    };
    render_screen_title(surf, ui.screen.title(ui.locale()), Some(sub), ui, pal);

    // Top-right Recents shortcut button (`targets[4]`)
    if let Some((idx, rec_b)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Recents)) {
        if rec_b.y < 200 {
            let mut rbuf = [0u8; 40];
            let rlbl = format_count_label("Recents (", ui.runtime.recents_count(), ")", &mut rbuf);
            draw_pill_button(
                surf, rec_b.x as usize, rec_b.y as usize, rec_b.w as usize, rec_b.h as usize, RADIUS_M,
                rlbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    // Search Capsule Bar (`LauncherToggleSearch`)
    if let Some((idx, s_bar)) = find_target_by_action(targets, UiAction::LauncherToggleSearch) {
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx) || ui.launcher_search_open;
        let bg = if pressed { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, s_bar.x as usize, s_bar.y as usize, s_bar.w as usize, s_bar.h as usize, 30, pal.base1, pressed, focused, pal);
        draw_icon(surf, s_bar.x as usize + 28, s_bar.y as usize + 34, 32, IconKind::Search, pal.accent);
        if ui.launcher_query_len == 0 {
            let hint = if ui.launcher_search_open {
                "Type below to filter apps..."
            } else {
                "Search apps by name..."
            };
            draw_string_aa(surf, s_bar.x as usize + 82, s_bar.y as usize + 34, hint, pal.text1, bg, 2);
        } else {
            draw_string_aa(surf, s_bar.x as usize + 82, s_bar.y as usize + 28, ui.launcher_query_str(), pal.text0, bg, sc);
        }
    }
    if ui.launcher_query_len > 0 {
        for (idx, &t) in targets.iter().enumerate() {
            if t.action == UiAction::LauncherSearchClear && t.y < 300 {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    "Clear", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
                break;
            }
        }
    }

    // Category filter bar
    for &cat in LauncherCategory::ALL.iter() {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::LauncherSetCategory(cat)) {
            let active = ui.launcher_category == cat;
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 24,
                cat.label(), if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    let default_sectioned = ui.launcher_category == LauncherCategory::All
        && ui.launcher_query_len == 0
        && !ui.launcher_search_open;

    if default_sectioned {
        draw_string_aa(surf, SCREEN_MARGIN_X + 6, 456, "Everyday", pal.text1, pal.base0, 2);
        surf.fill_rect(SCREEN_MARGIN_X + 6, 492, CONTENT_W - 12, 1, pal.border_subtle);
        for e in &LAUNCHER_CATALOG[..5] {
            if let Some((idx, t)) = find_launcher_body_target(targets, e.action) {
                render_launcher_tile(surf, e, t, cap == Some(idx), k_focus == Some(idx), pal.base0, 132, ui, pal);
            }
        }

        draw_string_aa(surf, SCREEN_MARGIN_X + 6, 780, "System & Intelligence", pal.text1, pal.base0, 2);
        surf.fill_rect(SCREEN_MARGIN_X + 6, 816, CONTENT_W - 12, 1, pal.border_subtle);
        for e in &LAUNCHER_CATALOG[5..11] {
            if let Some((idx, t)) = find_launcher_body_target(targets, e.action) {
                render_launcher_tile(surf, e, t, cap == Some(idx), k_focus == Some(idx), pal.base0, 122, ui, pal);
            }
        }

        // Subtle warm stone container cleanly setting Device Utilities apart from daily apps
        fill_rounded_rect(surf, SCREEN_MARGIN_X, 1348, CONTENT_W, 340, RADIUS_L, pal.surface_alt);
        draw_string_aa(surf, SCREEN_MARGIN_X + 24, 1374, "Device Utilities", pal.text1, pal.surface_alt, 2);
        for e in &LAUNCHER_CATALOG[11..14] {
            if let Some((idx, t)) = find_launcher_body_target(targets, e.action) {
                render_launcher_tile(surf, e, t, cap == Some(idx), k_focus == Some(idx), pal.surface_alt, 114, ui, pal);
            }
        }

        // Lower Quick Switch & Control Center Jump Cards (`y = 1768..1924`)
        draw_string_aa(surf, SCREEN_MARGIN_X + 6, 1720, "Quick Access", pal.text1, pal.base0, 2);
        surf.fill_rect(SCREEN_MARGIN_X + 6, 1752, CONTENT_W - 12, 1, pal.border_subtle);
        if let Some((idx, sw)) = targets.iter().enumerate().find(|(_, t)| t.label == "Switch Apps") {
            let pressed = cap == Some(idx);
            let bg = if pressed { pal.accent_soft } else { pal.base1 };
            draw_elevated_card(surf, sw.x as usize, sw.y as usize, sw.w as usize, sw.h as usize, RADIUS_L, pal.base1, pressed, k_focus == Some(idx), pal);
            draw_app_icon(surf, sw.x as usize + 22, sw.y as usize + 38, 64, AppIconKind::Recents, pal);
            let mut rb = [0u8; 40];
            let r_sub = if ui.runtime.recents_count() == 0 {
                "No open tasks"
            } else {
                format_count_label("", ui.runtime.recents_count(), " running apps", &mut rb)
            };
            draw_string_aa(surf, sw.x as usize + 106, sw.y as usize + 40, "Recent Apps", pal.text0, bg, sc);
            draw_string_aa(surf, sw.x as usize + 106, sw.y as usize + 90, r_sub, pal.text1, bg, 2);
        }
        if let Some((idx, cc)) = targets.iter().enumerate().find(|(_, t)| t.label == "Control Center") {
            let pressed = cap == Some(idx);
            let bg = if pressed { pal.accent_soft } else { pal.base1 };
            draw_elevated_card(surf, cc.x as usize, cc.y as usize, cc.w as usize, cc.h as usize, RADIUS_L, pal.base1, pressed, k_focus == Some(idx), pal);
            draw_app_icon(surf, cc.x as usize + 22, cc.y as usize + 38, 64, AppIconKind::QuickSettings, pal);
            let cc_sub = if ui.notifications.dnd_enabled {
                "DND On  -  Theme & Sound"
            } else if ui.settings.silent_mode() {
                "Silent  -  Theme & Alerts"
            } else {
                "Sound, Theme & AIS"
            };
            draw_string_aa(surf, cc.x as usize + 106, cc.y as usize + 40, "Control Center", pal.text0, bg, sc);
            draw_string_aa(surf, cc.x as usize + 106, cc.y as usize + 90, cc_sub, pal.text1, bg, 2);
        }

        // Calm footer summary card (`y = 1968..2108`, balances bottom canvas cleanly)
        fill_rounded_rect(surf, SCREEN_MARGIN_X, 1968, CONTENT_W, 136, RADIUS_L, pal.wallpaper_arc);
        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 20, 1994, CONTENT_W - 40, 40, "Sandboxed & offline-first  -  Zero hidden background services", pal.text0, pal.wallpaper_arc, 2);
        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 20, 2042, CONTENT_W - 40, 36, "Swipe up from bottom for Home  |  Hold for Recents", pal.text1, pal.wallpaper_arc, 2);
    } else if m_cnt == 0 {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 468, CONTENT_W, 320, RADIUS_L, pal.base1, false, false, pal);
        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 24, 518, CONTENT_W - 48, 48, "No matching applications", pal.text0, pal.base1, sc);
        draw_string_centered_aa(surf, SCREEN_MARGIN_X + 24, 576, CONTENT_W - 48, 40, "Try another keyword or clear your search filter", pal.text1, pal.base1, 2);
        if let Some((idx, clr)) = find_target_by_action(targets, UiAction::LauncherSearchClear) {
            if clr.y > 500 && clr.y < 1000 {
                draw_pill_button(
                    surf, clr.x as usize, clr.y as usize, clr.w as usize, clr.h as usize, RADIUS_M,
                    clr.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
        }
    } else {
        let max_vis = if ui.launcher_search_open { 6 } else { 11 };
        let show = m_cnt.min(max_vis);
        for i in 0..show {
            let e = &LAUNCHER_CATALOG[matched[i]];
            let Some((idx, card)) = find_launcher_body_target(targets, e.action) else {
                continue;
            };
            let pressed = cap == Some(idx);
            let bg = if pressed { pal.accent_soft } else { pal.base1 };
            draw_elevated_card(surf, card.x as usize, card.y as usize, card.w as usize, card.h as usize, RADIUS_L, pal.base1, pressed, k_focus == Some(idx), pal);
            draw_app_icon(surf, card.x as usize + 22, card.y as usize + 20, 76, e.icon, pal);
            draw_string_aa(surf, card.x as usize + 122, card.y as usize + 22, e.title, pal.text0, bg, sc);
            draw_string_aa(surf, card.x as usize + 122, card.y as usize + 68, e.subtitle, pal.text1, bg, 2);
            let badge_w = measure_str_px(e.category.label(), 2) + 32;
            draw_pill_badge(
                surf,
                (card.x as usize + card.w as usize).saturating_sub(badge_w + 68),
                card.y as usize + 36,
                40,
                e.category.label(),
                pal.surface_alt,
                pal.text1,
                2,
            );
            draw_icon(surf, card.x as usize + card.w as usize - 54, card.y as usize + 44, 26, IconKind::ChevronRight, pal.accent);
        }
    }

    // Touch QWERTY keyboard tray when search open
    if ui.launcher_search_open {
        fill_rounded_rect(surf, 20, 1716, 1040, 532, RADIUS_XL, pal.surface_alt);
        for (idx, &t) in targets.iter().enumerate() {
            let is_kbd = matches!(
                t.action,
                UiAction::LauncherSearchChar(_) | UiAction::LauncherSearchBackspace
            ) || (t.y >= 2100 && matches!(t.action, UiAction::LauncherSearchClear | UiAction::LauncherToggleSearch));
            if !is_kbd {
                continue;
            }
            let role = match t.action {
                UiAction::LauncherToggleSearch => ButtonRole::Primary,
                UiAction::LauncherSearchClear | UiAction::LauncherSearchBackspace => ButtonRole::Secondary,
                _ => ButtonRole::Secondary,
            };
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 18,
                t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }
}

fn format_recents_summary<'a>(
    ui: &IndosShellState,
    slot: AppSlot,
    buf: &'a mut [u8; 44],
) -> &'a str {
    match slot {
        AppSlot::Calendar => {
            let n = ui.calendar.active_count();
            if n == 0 {
                "No scheduled events"
            } else {
                let mut cb = [0u8; 40];
                let s = format_count_label("", n, " scheduled events", &mut cb);
                truncate_ascii_preview(s, 36, buf)
            }
        }
        AppSlot::Contacts => {
            let n = ui.contacts.active_count();
            if n == 0 {
                "No saved contacts"
            } else {
                let mut cb = [0u8; 40];
                let s = format_count_label("", n, " saved contacts", &mut cb);
                truncate_ascii_preview(s, 36, buf)
            }
        }
        AppSlot::Calculator => {
            if ui.calculator.history_count == 0 {
                "Standard & scientific calculator"
            } else {
                truncate_ascii_preview(ui.calculator.preview_str(), 32, buf)
            }
        }
        AppSlot::Clock => {
            if ui.clock_app.timer.running {
                "Countdown timer running"
            } else if ui.clock_app.stopwatch.running {
                "Stopwatch running"
            } else {
                "World clock, stopwatch & timer"
            }
        }
        AppSlot::Notes => {
            let doc = ui.runtime.notes.active();
            if doc.text().is_empty() {
                doc.title
            } else {
                truncate_ascii_preview(doc.text(), 32, buf)
            }
        }
        AppSlot::Settings => "Theme, privacy, clock & system",
        AppSlot::Notifications => "System alerts & reminders",
        AppSlot::WhyExplorer => "Permissions & activity log",
        AppSlot::AboutDevice => "Device overview",
        AppSlot::DisplayLab => "Display calibration",
        AppSlot::TouchStudio => "Capacitive touch pad",
        AppSlot::Diagnostics => "Hardware overview",
    }
}

fn render_recents<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let mut sub_buf = [0u8; 40];
    let sub = format_count_label("Open tasks: ", ui.runtime.recents_count(), " (tap card to resume)", &mut sub_buf);
    render_screen_title(surf, ui.screen.title(ui.locale()), Some(sub), ui, pal);

    let sc = ui.text_scale().body_scale().min(3);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, all)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::AppLauncher)) {
        draw_pill_button(
            surf, all.x as usize, all.y as usize, all.w as usize, all.h as usize, RADIUS_M,
            "All Apps", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, clr)) = find_target_by_action(targets, UiAction::ClearUnpinnedTasks) {
        draw_pill_button(
            surf, clr.x as usize, clr.y as usize, clr.w as usize, clr.h as usize, RADIUS_M,
            "Clear Unpinned", ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    // Empty state cleanly shifted below `y = 228` buttons
    let mut slots = [AppSlot::Notes; MAX_APPS];
    let cnt = ui.runtime.collect_recents(&mut slots).min(4);
    if cnt == 0 {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 324, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
        draw_app_icon(surf, SCREEN_MARGIN_X + 36, 400, 84, AppIconKind::Recents, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 148, 392, "No open apps right now", pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 148, 452, "Open Calendar, Clock, Notes or Calculator to switch tasks", pal.text1, pal.base1, 2);
        return;
    }

    for i in 0..cnt {
        let slot = slots[i];
        let inst = ui.runtime.instance(slot);
        let Some((c_idx, card)) = find_target_by_action(targets, UiAction::OpenApp(slot)) else {
            continue;
        };
        let pressed = cap == Some(c_idx);
        let focused = k_focus == Some(c_idx);
        let bg = if pressed { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(surf, card.x as usize, card.y as usize, card.w as usize, card.h as usize, RADIUS_L, pal.base1, pressed, focused, pal);

        draw_app_icon(surf, card.x as usize + 24, card.y as usize + 24, 72, app_slot_icon(slot), pal);
        let st_bg = match inst.state {
            AppLifecycleState::Foreground => pal.ok,
            AppLifecycleState::Background => pal.accent,
            AppLifecycleState::Suspended => pal.saffron,
            _ => pal.disabled_bg,
        };
        let state_lbl = match inst.state {
            AppLifecycleState::Foreground => "Active",
            AppLifecycleState::Background => "Open",
            AppLifecycleState::Suspended => "Paused",
            _ => "Closed",
        };
        let sw = draw_pill_badge(surf, card.x as usize + 116, card.y as usize + 24, 38, state_lbl, st_bg, pal.on_accent, 2);
        if inst.pinned {
            draw_pill_badge(surf, card.x as usize + 130 + sw, card.y as usize + 24, 38, "Pinned", pal.saffron_soft, pal.saffron, 2);
        }
        draw_string_aa(surf, card.x as usize + 116, card.y as usize + 82, inst.manifest.title, pal.text0, bg, sc);
        let mut sbuf = [0u8; 44];
        let summary = format_recents_summary(ui, slot, &mut sbuf);
        draw_string_aa(surf, card.x as usize + 28, card.y as usize + 150, summary, pal.text1, bg, 2);

        if let Some((p_idx, pin_b)) = find_target_by_action(targets, UiAction::ToggleAppPin(slot)) {
            let lbl = if inst.pinned { "Unpin" } else { "Pin" };
            draw_pill_button(
                surf, pin_b.x as usize, pin_b.y as usize, pin_b.w as usize, pin_b.h as usize, RADIUS_M,
                lbl, if inst.pinned { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(p_idx), k_focus == Some(p_idx), 2, pal,
            );
        }
        if let Some((x_idx, cls_b)) = find_target_by_action(targets, UiAction::CloseRecentsTask(slot)) {
            draw_pill_button(
                surf, cls_b.x as usize, cls_b.y as usize, cls_b.w as usize, cls_b.h as usize, RADIUS_M,
                "Close", ButtonRole::Destructive, cap == Some(x_idx), k_focus == Some(x_idx), 2, pal,
            );
        }
        if let Some((s_idx, sus_b)) = find_target_by_action(targets, UiAction::SuspendApp(slot)) {
            let lbl = if inst.state == AppLifecycleState::Suspended { "Paused" } else { "Pause" };
            draw_pill_button(
                surf, sus_b.x as usize, sus_b.y as usize, sus_b.w as usize, sus_b.h as usize, RADIUS_M,
                lbl, ButtonRole::Secondary, cap == Some(s_idx), k_focus == Some(s_idx), 2, pal,
            );
        }
    }
}

fn render_notes_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let doc = ui.runtime.notes.active();
    render_screen_title(surf, doc.title, Some(ui.status_banner), ui, pal);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    for &(act, role) in [
        (UiAction::NoteNextDoc, ButtonRole::Secondary),
        (UiAction::NoteSave, ButtonRole::Primary),
        (UiAction::NoteClear, ButtonRole::Secondary),
    ].iter() {
        if let Some((idx, t)) = find_target_by_action(targets, act) {
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    // Document Workspace Card (`y = 300..680`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 380, RADIUS_L, pal.base1, false, false, pal);
    let mut crc_buf = [0u8; 10];
    let crc_hex = format_hex32_buf(doc.current_crc32c() as u64, &mut crc_buf);
    let status_lbl = if ui.runtime.notes.dirty {
        "Unsaved edits (RAM)"
    } else if doc.verify_crc() {
        "CRC32C Verified"
    } else {
        "CRC32C Mismatch"
    };
    let st_bg = if ui.runtime.notes.dirty {
        pal.saffron_soft
    } else if doc.verify_crc() {
        pal.accent_soft
    } else {
        pal.alert
    };
    let st_fg = if ui.runtime.notes.dirty {
        pal.saffron
    } else if doc.verify_crc() {
        pal.accent
    } else {
        pal.on_accent
    };
    draw_pill_badge(surf, SCREEN_MARGIN_X + 28, 326, 44, status_lbl, st_bg, st_fg, 2);
    draw_mono_string(surf, 600, 336, "CRC32C:", pal.text1, 2);
    draw_mono_string(surf, 760, 336, crc_hex, pal.accent, 2);

    let txt = doc.text();
    if txt.is_empty() {
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 430, "Tap key chips below to compose...", pal.text1, pal.base1, sc);
    } else {
        let bytes = txt.as_bytes();
        let line_cap = 38usize;
        for row in 0..3 {
            let start = row * line_cap;
            if start >= bytes.len() {
                break;
            }
            let end = (start + line_cap).min(bytes.len());
            if let Ok(seg) = core::str::from_utf8(&bytes[start..end]) {
                draw_string_aa(surf, SCREEN_MARGIN_X + 32, 412 + row * 56, seg, pal.text0, pal.base1, sc);
            }
        }
    }
    let mut len_buf = [0u8; 40];
    let len_lbl = format_count_label("Bytes: ", doc.len, "/128 (Preserved across backgrounding)", &mut len_buf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 32, 620, len_lbl, pal.text1, pal.base1, 2);

    // Tactile composer chips (`targets[7..=12]`)
    for (idx, t) in targets.iter().enumerate() {
        match t.action {
            UiAction::NoteInsert(_) | UiAction::NoteBackspace => {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            UiAction::OpenScreen(ShellScreen::Recents) => {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    t.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            UiAction::SimulateAppFault(_) => {
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                    t.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }
            _ => {}
        }
    }
}

fn render_why_explorer<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(surf, ui.screen.title(ui.locale()), Some("Causal decision & provenance timeline"), ui, pal);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, f_btn)) = find_target_by_action(targets, UiAction::CycleWhyFilter) {
        let lbl = match ui.runtime.why_filter {
            crate::ui::app_runtime::WhyFilter::All => "Filter: All",
            crate::ui::app_runtime::WhyFilter::System => "Filter: System",
            crate::ui::app_runtime::WhyFilter::Security => "Filter: Security",
            crate::ui::app_runtime::WhyFilter::Apps => "Filter: Apps",
        };
        draw_pill_button(
            surf, f_btn.x as usize, f_btn.y as usize, f_btn.w as usize, f_btn.h as usize, RADIUS_M,
            lbl, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, s_btn)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Settings)) {
        draw_pill_button(
            surf, s_btn.x as usize, s_btn.y as usize, s_btn.w as usize, s_btn.h as usize, RADIUS_M,
            "Privacy Settings", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    let mut events = [WhyEvent::empty(); MAX_WHY_EVENTS];
    let cnt = ui.runtime.collect_why_events(&mut events).min(9);
    if cnt == 0 {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 320, CONTENT_W, 200, RADIUS_L, pal.base1, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, 376, "No matching causal events", pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, 436, "OS boot guards, consents & lifecycle transitions appear here", pal.text1, pal.base1, 2);
        return;
    }

    for i in 0..cnt {
        let ev = events[i];
        let ry = 304 + i * 204;
        draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 184, RADIUS_L, pal.base1, false, false, pal);
        let cat_bg = match ev.category {
            crate::ui::app_runtime::WhyCategory::Security => pal.alert,
            crate::ui::app_runtime::WhyCategory::System => pal.accent,
            crate::ui::app_runtime::WhyCategory::Apps => pal.saffron,
        };
        draw_pill_badge(surf, SCREEN_MARGIN_X + 28, ry + 18, 34, ev.category.label(), cat_bg, pal.on_accent, 2);
        draw_pill_badge(surf, SCREEN_MARGIN_X + 220, ry + 18, 34, ev.actor, pal.surface_alt, pal.text0, 2);
        let mut tbuf = [0u8; 40];
        let t_lbl = format_count_label("T+", ev.timestamp_sec as usize, "s", &mut tbuf);
        draw_string_aa(surf, SCREEN_MARGIN_X + CONTENT_W - 140, ry + 24, t_lbl, pal.text1, pal.base1, 2);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 72, ev.action, pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 124, ev.cause, pal.text1, pal.base1, 2);
    }
}

fn render_notif_panel<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    start_y: usize,
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, grp)) = find_target_by_action(targets, UiAction::ToggleNotifGrouping) {
        let lbl = if ui.notifications.group_by_app {
            "Grouped: By App"
        } else {
            "Order: Latest"
        };
        draw_pill_button(
            surf,
            grp.x as usize,
            grp.y as usize,
            grp.w as usize,
            grp.h as usize,
            RADIUS_M,
            lbl,
            if ui.notifications.group_by_app { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
    if let Some((idx, clr)) = find_target_by_action(targets, UiAction::ClearAllNotifs) {
        draw_pill_button(
            surf,
            clr.x as usize,
            clr.y as usize,
            clr.w as usize,
            clr.h as usize,
            RADIUS_M,
            "Clear Visible",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    let mut items = [NotificationEntry::empty(); MAX_NOTIFS];
    let cnt = ui.notifications.collect_visible(&mut items).min(NOTIF_VIEW_ROWS);
    if cnt == 0 {
        let empty_y = start_y + 100;
        draw_elevated_card(surf, SCREEN_MARGIN_X, empty_y, CONTENT_W, 200, RADIUS_L, pal.base1, false, false, pal);
        let msg = if ui.notifications.dnd_enabled {
            "Do Not Disturb is active"
        } else {
            "All caught up"
        };
        let hint = if ui.notifications.dnd_enabled {
            "Only Critical system alerts interrupt DND"
        } else {
            "Genuine OS & hardware notices appear here"
        };
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, empty_y + 48, msg, pal.text0, pal.base1, sc);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, empty_y + 108, hint, pal.text1, pal.base1, 2);
        return;
    }

    for i in 0..cnt {
        let item = items[i];
        let Some((c_idx, card)) = find_target_by_action(targets, UiAction::MarkNotifRead(item.id)) else {
            continue;
        };
        let pressed = cap == Some(c_idx);
        let focused = k_focus == Some(c_idx);
        let bg = if pressed { pal.accent_soft } else { pal.base1 };
        draw_elevated_card(
            surf, card.x as usize, card.y as usize, card.w as usize, card.h as usize, RADIUS_L, pal.base1,
            pressed, focused, pal,
        );
        if !item.is_read {
            fill_rounded_rect(surf, card.x as usize + 10, card.y as usize + 22, 8, card.h as usize - 44, 4, pal.accent);
        }
        draw_pill_badge(surf, card.x as usize + 30, card.y as usize + 18, 34, item.app_label, pal.surface_alt, pal.accent, 2);
        let pri_bg = if item.priority.overrides_dnd() { pal.alert } else { pal.saffron_soft };
        let pri_fg = if item.priority.overrides_dnd() { pal.on_accent } else { pal.saffron };
        draw_pill_badge(surf, card.x as usize + 260, card.y as usize + 18, 34, item.priority.label(), pri_bg, pri_fg, 2);
        if item.receipt_id.is_some() {
            draw_pill_badge(surf, card.x as usize + 460, card.y as usize + 18, 34, "Receipt", pal.accent_soft, pal.accent, 2);
        }
        let state_lbl = if item.is_read { "Read" } else { "New" };
        draw_string_aa(surf, card.x as usize + 650, card.y as usize + 24, state_lbl, pal.text1, bg, 2);
        draw_string_aa(surf, card.x as usize + 30, card.y as usize + 72, item.title_str(), pal.text0, bg, 2);
        draw_string_aa(surf, card.x as usize + 30, card.y as usize + 118, item.body_str(), pal.text1, bg, 2);

        if let Some((d_idx, dis)) = find_target_by_action(targets, UiAction::DismissNotif(item.id)) {
            draw_pill_button(
                surf, dis.x as usize, dis.y as usize, dis.w as usize, dis.h as usize, RADIUS_L,
                "Dismiss", ButtonRole::Secondary, cap == Some(d_idx), k_focus == Some(d_idx), 2, pal,
            );
        }
    }
}

fn render_receipts_panel<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    start_y: usize,
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let mut recs = [ConsentReceiptEntry::empty(); MAX_RECEIPTS];
    let cnt = ui.notifications.collect_active_receipts(&mut recs).min(NOTIF_VIEW_ROWS);

    if cnt == 0 {
        draw_elevated_card(surf, SCREEN_MARGIN_X, start_y, CONTENT_W, 200, RADIUS_L, pal.base1, false, false, pal);
        draw_string_aa(surf, SCREEN_MARGIN_X + 36, start_y + 48, "No active consent receipts", pal.text0, pal.base1, sc);
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 36,
            start_y + 108,
            "Receipts persist after dismissing notices until acknowledged",
            pal.text1,
            pal.base1,
            2,
        );
        return;
    }

    for i in 0..cnt {
        let rec = recs[i];
        let ry = start_y + i * 204;
        draw_elevated_card(surf, SCREEN_MARGIN_X, ry, 780, 184, RADIUS_L, pal.base1, false, false, pal);
        let mut rbuf = [0u8; 40];
        let rid_lbl = format_count_label("Receipt #", rec.receipt_id as usize, "", &mut rbuf);
        draw_pill_badge(surf, SCREEN_MARGIN_X + 28, ry + 18, 34, rid_lbl, pal.accent_soft, pal.accent, 2);
        draw_pill_badge(surf, SCREEN_MARGIN_X + 240, ry + 18, 34, rec.app_label, pal.surface_alt, pal.text0, 2);
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 72, rec.summary_str(), pal.text0, pal.base1, 2);
        let mut abuf = [0u8; 40];
        let audit_note = if let Some(seq) = rec.kernel_audit_seq {
            format_count_label("Kernel Audit seq #", seq as usize, " (SHA-256)", &mut abuf)
        } else {
            "Audit record preserved across notice dismiss"
        };
        draw_string_aa(
            surf,
            SCREEN_MARGIN_X + 28,
            ry + 118,
            audit_note,
            pal.text1,
            pal.base1,
            2,
        );

        if let Some((d_idx, dis)) = find_target_by_action(targets, UiAction::DismissReceipt(rec.receipt_id)) {
            draw_pill_button(
                surf, dis.x as usize, dis.y as usize, dis.w as usize, dis.h as usize, RADIUS_L,
                "Ack", ButtonRole::Primary, cap == Some(d_idx), k_focus == Some(d_idx), 2, pal,
            );
        }
    }
}

fn render_notifications_screen<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(surf, ui.screen.title(ui.locale()), Some(ui.status_banner), ui, pal);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, dnd)) = find_target_by_action(targets, UiAction::ToggleDnd) {
        let lbl = if ui.notifications.dnd_enabled { "DND: Enabled" } else { "DND: Off" };
        draw_pill_button(
            surf, dnd.x as usize, dnd.y as usize, dnd.w as usize, dnd.h as usize, RADIUS_M,
            lbl, if ui.notifications.dnd_enabled { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, rbt)) = find_target_by_action(targets, UiAction::SetShadeTab(ShadeViewTab::ConsentReceipts)) {
        let mut rbuf = [0u8; 40];
        let lbl = format_count_label("Receipts (", ui.notifications.active_receipt_count(), ")", &mut rbuf);
        draw_pill_button(
            surf, rbt.x as usize, rbt.y as usize, rbt.w as usize, rbt.h as usize, RADIUS_M,
            lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    render_notif_panel(surf, ui, targets, 304, pal);
}

fn render_brightness_slider_card<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    card_y: usize,
    compact: bool,
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let card_h = if compact { 120 } else { 180 };
    draw_elevated_card(
        surf,
        SCREEN_MARGIN_X,
        card_y,
        CONTENT_W,
        card_h,
        RADIUS_L,
        pal.base1,
        false,
        false,
        pal,
    );

    let pct = ui.settings.brightness_percent().clamp(10, 100);
    let mut bbuf = [0u8; 40];
    let title_lbl = format_count_label("Brightness: ", pct as usize, "%", &mut bbuf);
    let icon_y = if compact { card_y + 12 } else { card_y + 20 };
    let icon_sz = if compact { 28 } else { 34 };
    draw_icon(surf, SCREEN_MARGIN_X + 24, icon_y, icon_sz, IconKind::BrightnessSun, pal.accent);
    draw_string_aa(
        surf,
        SCREEN_MARGIN_X + 24 + icon_sz + 10,
        icon_y + 2,
        title_lbl,
        pal.text0,
        pal.base1,
        if compact { 2 } else { sc },
    );

    let badge_txt = snap.backlight_hw_label;
    let badge_h = if compact { 32 } else { 36 };
    let badge_y = if compact { card_y + 10 } else { card_y + 16 };
    let badge_w = crate::ui::font::measure_str_px(badge_txt, 2) + 32;
    let badge_x = (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(badge_w);
    draw_pill_badge(surf, badge_x, badge_y, badge_h, badge_txt, pal.surface_alt, pal.text1, 2);

    if let Some((idx, bm)) = find_target_by_action(targets, UiAction::StepBrightness(-10)) {
        draw_pill_button(
            surf,
            bm.x as usize,
            bm.y as usize,
            bm.w as usize,
            bm.h as usize,
            RADIUS_M,
            "-",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }
    if let Some((idx, bp)) = find_target_by_action(targets, UiAction::StepBrightness(10)) {
        draw_pill_button(
            surf,
            bp.x as usize,
            bp.y as usize,
            bp.w as usize,
            bp.h as usize,
            RADIUS_M,
            "+",
            ButtonRole::Secondary,
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }
    if let Some((idx, bar)) = find_target_by_action(targets, UiAction::ApplyBrightnessBar) {
        let track_h = if compact { 18usize } else { 24usize };
        let track_y = bar.y as usize + (bar.h as usize).saturating_sub(track_h) / 2;
        fill_rounded_rect(
            surf,
            bar.x as usize,
            track_y,
            bar.w as usize,
            track_h,
            track_h / 2,
            pal.surface_alt,
        );
        let pad = 16usize;
        let usable = (bar.w as usize).saturating_sub(pad * 2).max(1);
        let knob_cx = bar.x as usize + pad + (usable * (pct as usize - 10)) / 90;
        let fill_w = (knob_cx.saturating_sub(bar.x as usize) + track_h / 2).min(bar.w as usize);
        fill_rounded_rect(surf, bar.x as usize, track_y, fill_w, track_h, track_h / 2, pal.accent);
        let knob_d = if compact { 36usize } else { 42usize };
        let knob_x = knob_cx.saturating_sub(knob_d / 2);
        let knob_y = bar.y as usize + (bar.h as usize).saturating_sub(knob_d) / 2;
        let ring_col = if cap == Some(idx) || k_focus == Some(idx) {
            pal.border_focus
        } else {
            pal.accent
        };
        fill_rounded_rect(surf, knob_x, knob_y, knob_d, knob_d, knob_d / 2, ring_col);
        fill_rounded_rect(
            surf,
            knob_x + 5,
            knob_y + 5,
            knob_d - 10,
            knob_d - 10,
            (knob_d - 10) / 2,
            pal.base1,
        );
    }

    if !compact {
        let mut mbuf = [0u8; 72];
        let mut mpos = 0usize;
        push_ascii_slice(&mut mbuf, &mut mpos, "Path: ");
        push_ascii_slice(&mut mbuf, &mut mpos, snap.backlight_mode_label);
        push_ascii_slice(&mut mbuf, &mut mpos, " | Safe 10-100% floor");
        if let Ok(mode_line) = core::str::from_utf8(&mbuf[..mpos]) {
            draw_string_aa(
                surf,
                SCREEN_MARGIN_X + 24,
                card_y + 142,
                mode_line,
                pal.text1,
                pal.base1,
                2,
            );
        }
    }
}

fn render_quick_settings<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    // Centered grab handle pill
    fill_rounded_rect(surf, 500, 82, 80, 10, 5, pal.border_subtle);
    let title = if ui.shade_expanded {
        "Control Center"
    } else {
        ui.screen.title(ui.locale())
    };
    render_screen_title(surf, title, Some(ui.status_banner), ui, pal);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    if let Some((idx, exp_btn)) = find_target_by_action(targets, UiAction::SetShadeExpanded(!ui.shade_expanded)) {
        draw_pill_button(
            surf,
            exp_btn.x as usize,
            exp_btn.y as usize,
            exp_btn.w as usize,
            exp_btn.h as usize,
            RADIUS_M,
            exp_btn.label,
            if ui.shade_expanded { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }

    // Segmented Top Shade Tabs (`Controls | Notifications | Receipts`)
    let mut nbuf = [0u8; 40];
    let mut rbuf = [0u8; 40];
    let notif_lbl = format_count_label("Notices (", ui.notifications.visible_count(), ")", &mut nbuf);
    let rcpt_lbl = format_count_label("Receipts (", ui.notifications.active_receipt_count(), ")", &mut rbuf);
    let seg_tabs = [
        (ShadeViewTab::QuickControls, "Controls"),
        (ShadeViewTab::Notifications, notif_lbl),
        (ShadeViewTab::ConsentReceipts, rcpt_lbl),
    ];
    for &(tab, lbl) in seg_tabs.iter() {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::SetShadeTab(tab)) {
            let active = ui.notifications.active_tab == tab;
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                lbl, if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    match ui.notifications.active_tab {
        ShadeViewTab::Notifications => {
            render_notif_panel(surf, ui, targets, 324, pal);
            return;
        }
        ShadeViewTab::ConsentReceipts => {
            render_receipts_panel(surf, ui, targets, 324, pal);
            return;
        }
        ShadeViewTab::QuickControls => {}
    }

    // Consumer 3x2 Control Grid (`Wi-Fi | Bluetooth`, `Silent | DND`, `Theme | Text Size`)
    let wifi_act = UiAction::OpenSettingsCategory(SettingsCategory::Network);
    let bt_act = UiAction::OpenSettingsCategory(SettingsCategory::Bluetooth);
    let silent = ui.settings.silent_mode();
    let mut wbuf = [0u8; 40];
    let wifi_sub = if ui.wifi_hw_ready {
        ui.wifi.phase.label()
    } else if ui.wifi.active_profile_count() > 0 {
        format_count_label("", ui.wifi.active_profile_count(), " saved (HW pend)", &mut wbuf)
    } else {
        "HW pending"
    };
    let mut bbuf = [0u8; 40];
    let bt_sub = if ui.bt_hw_ready {
        ui.bluetooth.phase.label()
    } else if ui.bluetooth.paired_count() > 0 {
        format_count_label("", ui.bluetooth.paired_count(), " paired (HW)", &mut bbuf)
    } else {
        "HW pending"
    };
    let tiles = [
        (wifi_act, "Wi-Fi", wifi_sub, IconKind::Wifi, ui.wifi.desired_enabled, !ui.wifi_hw_ready),
        (bt_act, "Bluetooth", bt_sub, IconKind::Bluetooth, ui.bluetooth.desired_enabled, !ui.bt_hw_ready),
        (
            UiAction::ToggleSilentMode,
            "Silent Mode",
            if silent { "Silent On" } else { "Ring Policy" },
            IconKind::VolumeSound,
            silent,
            false,
        ),
        (
            UiAction::ToggleDnd,
            "Do Not Disturb",
            if ui.notifications.dnd_enabled { "DND Active" } else { "All Alerts" },
            IconKind::Bell,
            ui.notifications.dnd_enabled,
            false,
        ),
        (
            UiAction::CycleTheme,
            "Theme",
            ui.theme().short_label(),
            IconKind::ThemeSunMoon,
            ui.theme() != ThemeId::LightCrisp,
            false,
        ),
        (
            UiAction::CycleTextScale,
            "Text Size",
            ui.text_scale().short_label(),
            IconKind::DisplayBars,
            ui.text_scale() != TextScale::Standard,
            false,
        ),
    ];
    for &(act, lbl, val, ic, is_active, is_unavailable) in tiles.iter() {
        let Some((idx, t)) = find_target_by_action(targets, act) else {
            continue;
        };
        let pressed = cap == Some(idx);
        let focused = k_focus == Some(idx);
        let bg = if pressed {
            pal.accent_soft
        } else if is_unavailable {
            pal.surface_alt
        } else if is_active {
            pal.accent
        } else {
            pal.base1
        };
        let fg = if pressed {
            pal.accent
        } else if is_unavailable {
            pal.disabled_fg
        } else if is_active {
            pal.on_accent
        } else {
            pal.text0
        };
        let sub_fg = if pressed {
            pal.text1
        } else if is_unavailable {
            pal.disabled_fg
        } else if is_active {
            pal.accent_soft
        } else {
            pal.text1
        };
        draw_elevated_card(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_L,
            bg,
            pressed,
            focused,
            pal,
        );
        let badge_bg = if is_unavailable {
            pal.disabled_bg
        } else if is_active && !pressed {
            pal.border_focus
        } else {
            pal.surface_alt
        };
        fill_rounded_rect(surf, t.x as usize + 22, t.y as usize + 34, 68, 68, 22, badge_bg);
        draw_icon(surf, t.x as usize + 36, t.y as usize + 48, 40, ic, fg);
        draw_string_aa(surf, t.x as usize + 108, t.y as usize + 32, lbl, fg, bg, sc);
        draw_string_aa(surf, t.x as usize + 108, t.y as usize + 82, val, sub_fg, bg, 2);
    }

    // AIS Policy Banner (`CycleAisMode`) + 1-Tap Kill Switch (`ToggleAisKillSwitch`)
    let ais = ui.notifications.ais_mode;
    if let Some((idx, p_card)) = find_target_by_action(targets, UiAction::CycleAisMode) {
        let pressed = cap == Some(idx);
        let card_bg = if ais == AisSafetyMode::Killed { pal.alert } else { pal.base1 };
        let fg = if ais == AisSafetyMode::Killed && !pressed { pal.on_accent } else { pal.text0 };
        let sub = if ais == AisSafetyMode::Killed && !pressed { pal.on_accent } else { pal.text1 };
        draw_elevated_card(
            surf, p_card.x as usize, p_card.y as usize, p_card.w as usize, p_card.h as usize,
            RADIUS_L, card_bg, pressed, k_focus == Some(idx), pal,
        );
        fill_rounded_rect(surf, p_card.x as usize + 24, p_card.y as usize + 42, 68, 68, 22, pal.surface_alt);
        draw_icon(surf, p_card.x as usize + 38, p_card.y as usize + 56, 40, IconKind::Shield, pal.accent);
        draw_string_aa(surf, p_card.x as usize + 112, p_card.y as usize + 34, "AIS Safety Policy", fg, card_bg, sc);
        draw_string_aa(surf, p_card.x as usize + 112, p_card.y as usize + 88, ais.label(), sub, card_bg, 2);
    }
    if let Some((idx, k_btn)) = find_target_by_action(targets, UiAction::ToggleAisKillSwitch) {
        let lbl = if ais == AisSafetyMode::Killed { "Restore AIS" } else { "Kill Switch" };
        let role = if ais == AisSafetyMode::Killed { ButtonRole::Primary } else { ButtonRole::Destructive };
        draw_pill_button(
            surf, k_btn.x as usize, k_btn.y as usize, k_btn.w as usize, k_btn.h as usize,
            RADIUS_L, lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    if ui.shade_expanded {
        // Expanded Control Center: Brightness Slider + Volume Stepper + Honest Vibrate + Footer
        render_brightness_slider_card(surf, ui, snap, targets, 956, false, pal);

        // Volume Control Card (`Vol -`, `Media Volume`, `Vol +`)
        let vol_card_y = 1152usize;
        draw_elevated_card(surf, SCREEN_MARGIN_X, vol_card_y, 668, 156, RADIUS_L, pal.base1, false, false, pal);
        if let Some((idx, vm)) = find_target_by_action(targets, UiAction::StepVolume(-10)) {
            draw_pill_button(
                surf, vm.x as usize + 12, vm.y as usize + 24, vm.w as usize - 24, vm.h as usize - 48, RADIUS_M,
                "-", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        let mut vbuf = [0u8; 40];
        let v_pct = if ui.settings.silent_mode() { 0 } else { ui.settings.volume_percent() as usize };
        let v_lbl = format_count_label("Volume: ", v_pct, "%", &mut vbuf);
        draw_icon(surf, SCREEN_MARGIN_X + 150, vol_card_y + 24, 34, IconKind::VolumeSound, if ui.settings.silent_mode() { pal.disabled_fg } else { pal.accent });
        draw_string_aa(surf, SCREEN_MARGIN_X + 196, vol_card_y + 26, v_lbl, pal.text0, pal.base1, sc);
        fill_rounded_rect(surf, SCREEN_MARGIN_X + 150, vol_card_y + 78, 368, 22, 11, pal.surface_alt);
        if v_pct > 0 {
            let vw = (368usize * v_pct / 100).max(22);
            fill_rounded_rect(surf, SCREEN_MARGIN_X + 150, vol_card_y + 78, vw, 22, 11, pal.accent);
        }
        draw_string_aa(surf, SCREEN_MARGIN_X + 150, vol_card_y + 114, "WCD9385 codec pending", pal.text1, pal.base1, 2);
        if let Some((idx, vp)) = find_target_by_action(targets, UiAction::StepVolume(10)) {
            draw_pill_button(
                surf, vp.x as usize + 12, vp.y as usize + 24, vp.w as usize - 24, vp.h as usize - 48, RADIUS_M,
                "+", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }

        // Honest Vibrate / Haptics Tile (`UnavailableNoDriver`)
        if let Some((idx, vib)) = find_target_by_action(targets, UiAction::ShowUnavailable("Vibrate unavailable: QTI Haptics driver pending (SP-95)")) {
            let pressed = cap == Some(idx);
            let bg = if pressed { pal.accent_soft } else { pal.surface_alt };
            draw_elevated_card(
                surf, vib.x as usize, vib.y as usize, vib.w as usize, vib.h as usize, RADIUS_L,
                bg, pressed, k_focus == Some(idx), pal,
            );
            draw_string_aa(surf, vib.x as usize + 26, vib.y as usize + 34, "Vibrate", pal.disabled_fg, bg, sc);
            draw_string_aa(surf, vib.x as usize + 26, vib.y as usize + 84, "No Haptics Driver", pal.disabled_fg, bg, 2);
        }

        // Clean Footer (`Notifications` + `All Settings`)
        if let Some((idx, n_btn)) = targets.iter().enumerate().find(|(_, t)| t.label == "Notifications" && t.y >= 1300) {
            draw_pill_button(
                surf, n_btn.x as usize, n_btn.y as usize, n_btn.w as usize, n_btn.h as usize, RADIUS_M,
                "Notifications", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        if let Some((idx, set)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Settings)) {
            draw_pill_button(
                surf, set.x as usize, set.y as usize, set.w as usize, set.h as usize, RADIUS_M,
                set.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }

        fill_rounded_rect(surf, 480, 1460, 120, 10, 5, pal.border_focus);
        draw_string_centered_aa(surf, 120, 1484, 840, 36, "Swipe up to collapse Control Center", pal.text1, pal.base0, 2);
    } else {
        // Compact shade brightness strip + full-control expander
        render_brightness_slider_card(surf, ui, snap, targets, 956, true, pal);
        if let Some((idx, full_btn)) = targets.iter().enumerate().find(|(_, t)| t.label == "Full Controls") {
            draw_pill_button(
                surf, full_btn.x as usize, full_btn.y as usize, full_btn.w as usize, full_btn.h as usize, RADIUS_M,
                full_btn.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        if let Some((idx, set)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::Settings)) {
            draw_pill_button(
                surf, set.x as usize, set.y as usize, set.w as usize, set.h as usize, RADIUS_M,
                set.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }

        fill_rounded_rect(surf, 480, 1218, 120, 10, 5, pal.border_focus);
        draw_string_centered_aa(surf, 100, 1242, 880, 36, "Swipe down for full controls  |  Swipe up to dismiss", pal.text1, pal.base0, 2);
    }
}

fn render_grouped_row<S: PixelSurface + ?Sized>(
    surf: &mut S,
    t: UiTarget,
    value: &str,
    pressed: bool,
    focused: bool,
    draw_divider_below: bool,
    scale: usize,
    pal: &ThemePalette,
) {
    let row_bg = if pressed { pal.accent_soft } else { pal.base1 };
    if pressed {
        fill_rounded_rect(surf, t.x as usize + 8, t.y as usize + 8, t.w as usize - 16, t.h as usize - 16, RADIUS_S, pal.accent_soft);
    }
    if focused {
        draw_rounded_ring(surf, t.x as usize + 4, t.y as usize + 4, t.w as usize - 8, t.h as usize - 8, RADIUS_S, 3, pal.border_focus);
    }
    draw_string_aa(surf, t.x as usize + 32, t.y as usize + 38, t.label, pal.text0, row_bg, scale);
    let val_w = crate::ui::font::measure_str_px(value, 2);
    let vx = (t.x as usize + t.w as usize).saturating_sub(val_w + 76);
    draw_string_aa(surf, vx, t.y as usize + 40, value, pal.accent, row_bg, 2);
    draw_icon(surf, t.x as usize + t.w as usize - 54, t.y as usize + 42, 26, IconKind::ChevronRight, pal.text1);
    if draw_divider_below {
        surf.fill_rect(t.x as usize + 32, t.y as usize + t.h as usize - 1, t.w as usize - 64, 1, pal.border_subtle);
    }
}

fn render_settings<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cat = ui.settings_category;
    let title = if cat == SettingsCategory::Root {
        ui.screen.title(ui.locale())
    } else {
        cat.title()
    };
    render_screen_title(surf, title, Some(cat.subtitle()), ui, pal);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    // Top Integrity & Persistence Status Strip (`y = 204` on Root, right side of Back pill on Sub-views)
    let int_ok = ui.settings.verify_integrity();
    let posture = ui.settings.persistence_posture();
    let int_bg = if int_ok { pal.surface_alt } else { pal.alert };
    let int_fg = if int_ok { pal.ok } else { pal.on_accent };
    let int_lbl = if !int_ok {
        "Integrity Mismatch"
    } else if posture == PersistencePosture::IndFsPersistent {
        "FNV-1a OK - Persistent"
    } else {
        "FNV-1a OK - RAM-Only"
    };
    if cat != SettingsCategory::Root {
        if let Some((idx, back_t)) = find_target_by_action(targets, UiAction::SetSettingsCategory(SettingsCategory::Root)) {
            draw_pill_button(
                surf, back_t.x as usize, back_t.y as usize, back_t.w as usize, back_t.h as usize,
                RADIUS_M, "< All Settings", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
        draw_pill_badge(surf, 636, 212, 52, int_lbl, int_bg, int_fg, 2);
    } else {
        draw_pill_badge(surf, 636, 118, 48, int_lbl, int_bg, int_fg, 2);
    }

    match cat {
        SettingsCategory::Root => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 256, CONTENT_W, 672, RADIUS_L, pal.base1, false, false, pal);
            let mut app_buf = [0u8; 40];
            let app_val = if ui.settings.high_contrast() { "High Contrast" } else { ui.theme().short_label() };
            let priv_cnt = ui.settings.granted_consent_count();
            let priv_val = format_count_label("", priv_cnt, "/4 Active", &mut app_buf);
            let mut w_buf = [0u8; 40];
            let wifi_val = if ui.wifi_hw_ready {
                ui.wifi.phase.label()
            } else if ui.wifi.active_profile_count() > 0 {
                format_count_label("", ui.wifi.active_profile_count(), " saved", &mut w_buf)
            } else {
                "HW pending"
            };
            let mut b_buf = [0u8; 40];
            let bt_val = if ui.bt_hw_ready {
                ui.bluetooth.phase.label()
            } else if ui.bluetooth.paired_count() > 0 {
                format_count_label("", ui.bluetooth.paired_count(), " paired", &mut b_buf)
            } else {
                "HW pending"
            };
            let mut a_buf = [0u8; 40];
            let aud_val = if ui.settings.silent_mode() {
                "Silent"
            } else {
                format_count_label("Sound ", ui.settings.volume_percent() as usize, "%", &mut a_buf)
            };
            let root_vals = [
                (UiAction::SetSettingsCategory(SettingsCategory::Network), wifi_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Bluetooth), bt_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Audio), aud_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Appearance), app_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Navigation), ui.reticle_mode().label(), true),
                (UiAction::SetSettingsCategory(SettingsCategory::Privacy), priv_val, true),
                (UiAction::SetSettingsCategory(SettingsCategory::Accessibility), ui.text_scale().label(), true),
                (UiAction::SetSettingsCategory(SettingsCategory::System), ui.locale().name(), false),
            ];
            for &(act, val, div) in root_vals.iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }

            draw_string_aa(surf, 52, 952, "Device & Engineering", pal.text1, pal.base0, 2);
            draw_elevated_card(surf, SCREEN_MARGIN_X, 992, CONTENT_W, 224, RADIUS_L, pal.base1, false, false, pal);
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::AboutDevice)) {
                render_grouped_row(surf, t, "Moto G60", cap == Some(idx), k_focus == Some(idx), true, sc, pal);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::OpenScreen(ShellScreen::HardwareDiagnostics)) {
                render_grouped_row(surf, t, "Isolated", cap == Some(idx), k_focus == Some(idx), false, sc, pal);
            }
        }
        SettingsCategory::Network => render_settings_network(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Bluetooth => render_settings_bluetooth(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Audio => render_settings_audio(surf, ui, snap, targets, sc, pal),
        SettingsCategory::Appearance => {
            for &th in [
                ThemeId::LightCrisp,
                ThemeId::IndigoDark,
                ThemeId::OledBlack,
                ThemeId::AmberNight,
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::SelectTheme(th)) {
                    let active = ui.theme() == th;
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                        th.label(), if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                        cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }
            draw_elevated_card(surf, SCREEN_MARGIN_X, 576, CONTENT_W, 336, RADIUS_L, pal.base1, false, false, pal);
            let hc_val = if ui.settings.high_contrast() { "On" } else { "Off" };
            for &(act, val, div) in [
                (UiAction::CycleTextScale, ui.text_scale().label(), true),
                (UiAction::ToggleHighContrast, hc_val, true),
                (UiAction::OpenScreen(ShellScreen::DisplayTest), "Pattern grid", false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }
            render_brightness_slider_card(surf, ui, snap, targets, 936, false, pal);
        }
        SettingsCategory::Navigation => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 316, CONTENT_W, 336, RADIUS_L, pal.base1, false, false, pal);
            let anim_v = if ui.reduced_motion() { "Reduced" } else { "Standard 220ms" };
            for &(act, val, div) in [
                (UiAction::ToggleReducedMotion, anim_v, true),
                (UiAction::ToggleReticle, ui.reticle_mode().label(), true),
                (UiAction::OpenScreen(ShellScreen::TouchTest), "Draw & verify", false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }
        }
        SettingsCategory::Privacy => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 96, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 336, "Kernel broker & policy enforced permissions", pal.text0, pal.surface_alt, 2);
            let mut sbuf = [0u8; 40];
            let sec_badge = if let Some(seq) = ui.last_audit_seq {
                format_count_label("Audit #", seq as usize, "", &mut sbuf)
            } else {
                "Security Spine"
            };
            let sec_w = crate::ui::font::measure_str_px(sec_badge, 2) + 32;
            let sec_x = (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(sec_w + 24);
            draw_pill_badge(surf, sec_x, 328, 48, sec_badge, pal.accent_soft, pal.accent, 2);
            for &scope in ConsentScope::ALL.iter() {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleConsent(scope)) {
                    let granted = ui.settings.is_consent_granted(scope);
                    let pressed = cap == Some(idx);
                    let focused = k_focus == Some(idx);
                    draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, pressed, focused, pal);
                    let badge_lbl = if granted { "Granted" } else { "Revoked" };
                    let b_w = crate::ui::font::measure_str_px(badge_lbl, 2) + 32;
                    let b_x = (t.x as usize + t.w as usize).saturating_sub(b_w + 24);
                    let lbl_scale = sc.min(2);
                    draw_string_aa(surf, t.x as usize + 30, t.y as usize + 38, scope.label(), pal.text0, if pressed { pal.accent_soft } else { pal.base1 }, lbl_scale);
                    draw_pill_badge(
                        surf,
                        b_x,
                        t.y as usize + 28,
                        52,
                        badge_lbl,
                        if granted { pal.accent } else { pal.alert },
                        pal.on_accent,
                        2,
                    );
                }
            }
        }
        SettingsCategory::Accessibility => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 316, CONTENT_W, 672, RADIUS_L, pal.base1, false, false, pal);
            let hc_val = if ui.settings.high_contrast() { "Enabled" } else { "Off" };
            let mut zbuf = [0u8; 40];
            let zoom_val = format_count_label("", ui.settings.magnifier_percent() as usize, "%", &mut zbuf);
            let sw_val = if ui.settings.switch_scan_enabled() { "Scanning" } else { "Off" };
            let anim_v = if ui.reduced_motion() { "Reduced" } else { "Standard" };
            for &(act, val, div) in [
                (UiAction::ToggleHighContrast, hc_val, true),
                (UiAction::CycleTextScale, ui.text_scale().label(), true),
                (UiAction::CycleMagnifier, zoom_val, true),
                (UiAction::ToggleSwitchAccess, sw_val, true),
                (UiAction::ToggleReducedMotion, anim_v, true),
                (UiAction::ToggleReticle, ui.reticle_mode().label(), false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }
        }
        SettingsCategory::System => {
            draw_elevated_card(surf, SCREEN_MARGIN_X, 316, CONTENT_W, 672, RADIUS_L, pal.base1, false, false, pal);
            let mut rbuf = [0u8; 40];
            let rev_s = format_count_label("Rev #", ui.settings.revision() as usize, "", &mut rbuf);
            let fmt_s = if ui.settings.clock_24h() { "24-Hour" } else { "12-Hour" };
            for &(act, val, div) in [
                (UiAction::CycleTimezone, ui.settings.timezone().label(), true),
                (UiAction::ToggleClock24h, fmt_s, true),
                (UiAction::CycleLocale, ui.locale().name(), true),
                (UiAction::VerifySettingsIntegrity, rev_s, true),
                (UiAction::ResetSettingsDefaults, "Factory safe", true),
                (UiAction::OpenScreen(ShellScreen::AboutDevice), "Moto G60", true),
                (UiAction::OpenScreen(ShellScreen::HardwareDiagnostics), "Isolated", false),
            ].iter() {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    render_grouped_row(surf, t, val, cap == Some(idx), k_focus == Some(idx), div, sc, pal);
                }
            }

            // Honest Storage Posture Card (`INV-UFS-JRN-003` vs IndFS WAL + checksum)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 1016, CONTENT_W, 196, RADIUS_L, pal.surface_alt, false, false, pal);
            let mut cbuf = [0u8; 20];
            let c_hex = format_u64_buf(ui.settings.checksum(), &mut cbuf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 30, 1044, "Persistence Posture", pal.text0, pal.surface_alt, sc);
            draw_string_aa(surf, SCREEN_MARGIN_X + 30, 1098, ui.settings.persistence_posture().detail_label(), pal.text1, pal.surface_alt, 2);
            draw_mono_string(surf, SCREEN_MARGIN_X + 30, 1152, "FNV1A:", pal.text1, 2);
            draw_mono_string(surf, SCREEN_MARGIN_X + 160, 1152, c_hex, pal.accent, 2);
            if ui.persisted_boot_count > 0 {
                let mut bbuf = [0u8; 40];
                let boot_s = format_count_label("Boot #", ui.persisted_boot_count as usize, "", &mut bbuf);
                draw_pill_badge(surf, SCREEN_MARGIN_X + 700, 1142, 44, boot_s, pal.accent_soft, pal.accent, 2);
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::RestartDevice) {
                draw_pill_button(
                    surf,
                    t.x as usize,
                    t.y as usize,
                    t.w as usize,
                    t.h as usize,
                    RADIUS_M,
                    t.label,
                    ButtonRole::Primary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    sc,
                    pal,
                );
            }
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ShutdownDevice) {
                draw_pill_button(
                    surf,
                    t.x as usize,
                    t.y as usize,
                    t.w as usize,
                    t.h as usize,
                    RADIUS_M,
                    t.label,
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    sc,
                    pal,
                );
            }
        }
    }

    if !matches!(
        cat,
        SettingsCategory::Network | SettingsCategory::Bluetooth | SettingsCategory::Audio
    ) {
        let banner_y = if cat == SettingsCategory::System { 1364 } else { 1268 };
        draw_string_centered_aa(surf, 100, banner_y, 880, 44, ui.status_banner, pal.text1, pal.base0, 2);
    }
}

fn render_settings_audio<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    let pcm = AudioPcmRingSpec::CANONICAL_48K;

    // 1. LPASS / Bolero / WCD937x & Vibrator LDO Discovery Card (`y = 300..548`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 248, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "LPASS Audio & Haptics", pal.text0, pal.base1, sc);
    let badge_bg = if snap.audio_driver_ready { pal.accent_soft } else { pal.saffron_soft };
    let badge_fg = if snap.audio_driver_ready { pal.accent } else { pal.saffron };
    draw_pill_badge(
        surf,
        740,
        324,
        42,
        if snap.audio_driver_ready { "PCM Ready" } else { "HW Pending" },
        badge_bg,
        badge_fg,
        2,
    );
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, snap.audio_status_label, pal.text1, pal.base1, 2);

    let mut rbuf = [0u8; 40];
    let ring_s = format_count_label("48kHz / 16b / 2ch  (", pcm.ring_bytes() / 1024, " KiB ring)", &mut rbuf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 434, "PCM Ring", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 434, 620, ring_s, pal.text0, pal.base1, 2);

    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 482, "Haptics", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 482, 680, snap.haptics_status_label, pal.text1, pal.base1, 2);

    // 2. Sound Mode Selector (`Sound | Silent | Vibrate`, `y = 572`)
    for &mode in SoundMode::ALL.iter() {
        if let Some((idx, t)) = find_target_by_action(targets, UiAction::SetSoundMode(mode)) {
            let active = ui.settings.sound_mode() == mode;
            let role = if mode == SoundMode::VibrateOnly && !snap.haptics_driver_ready {
                ButtonRole::Unavailable
            } else if active {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            };
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M,
                mode.label(), role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    // 3. Per-Stream Volume Steppers (`Media`, `Ring`, `Alarm`, `y = 684..1130`)
    for (i, &stream) in AudioStreamKind::ALL.iter().enumerate() {
        let ry = 684 + i * 152;
        draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 132, RADIUS_L, pal.base1, false, false, pal);
        let pct = ui.settings.stream_volume(stream) as usize;
        let muted = ui.settings.silent_mode() && matches!(stream, AudioStreamKind::Media | AudioStreamKind::Ring);
        let disp_pct = if muted { 0 } else { pct };

        if let Some((idx, vm)) = find_target_by_action(targets, UiAction::StepStreamVolume(stream, -10)) {
            draw_pill_button(
                surf, vm.x as usize, vm.y as usize, vm.w as usize, vm.h as usize, RADIUS_M,
                "-", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
        let mut lbuf = [0u8; 40];
        let lbl = format_count_label(
            match stream {
                AudioStreamKind::Media => "Media Volume: ",
                AudioStreamKind::Ring => "Ring Volume: ",
                AudioStreamKind::Alarm => "Alarm Volume: ",
            },
            disp_pct,
            "%",
            &mut lbuf,
        );
        draw_string_aa(surf, SCREEN_MARGIN_X + 168, ry + 26, lbl, pal.text0, pal.base1, sc);
        fill_rounded_rect(surf, SCREEN_MARGIN_X + 168, ry + 84, 628, 22, 11, pal.surface_alt);
        if disp_pct > 0 {
            let bw = (628usize * disp_pct / 100).max(22);
            fill_rounded_rect(surf, SCREEN_MARGIN_X + 168, ry + 84, bw, 22, 11, pal.accent);
        }
        if let Some((idx, vp)) = find_target_by_action(targets, UiAction::StepStreamVolume(stream, 10)) {
            draw_pill_button(
                surf, vp.x as usize, vp.y as usize, vp.w as usize, vp.h as usize, RADIUS_M,
                "+", ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), sc, pal,
            );
        }
    }

    // 4. Hardware-Gated Output Routing (`y = 1148..1396`)
    draw_string_aa(surf, SCREEN_MARGIN_X + 8, 1136, "Output Routing (Hardware Gated)", pal.text1, pal.base0, 2);
    for &route in AudioOutputRoute::ALL.iter() {
        if let Some((idx, rt)) = find_target_by_action(targets, UiAction::SelectAudioRoute(route)) {
            let avail = SystemSettingsStore::route_available(route, snap.audio_driver_ready, snap.bt_driver_ready);
            let active = ui.settings.audio_route() == route && avail;
            let role = if !avail {
                ButtonRole::Unavailable
            } else if active {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            };
            draw_pill_button(
                surf, rt.x as usize, rt.y as usize, rt.w as usize, rt.h as usize, RADIUS_M,
                route.label(), role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    draw_string_centered_aa(surf, 80, 1424, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
}

fn render_settings_bluetooth<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    // 1. WCN3990 H4/HSUART Hardware Discovery Card (`y = 300..540`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "WCN3990 Bluetooth HCI", pal.text0, pal.base1, sc);
    let badge_bg = if snap.bt_driver_ready {
        pal.accent_soft
    } else {
        pal.saffron_soft
    };
    let badge_fg = if snap.bt_driver_ready {
        pal.accent
    } else {
        pal.saffron
    };
    draw_pill_badge(surf, 760, 324, 42, ui.bluetooth.phase.label(), badge_bg, badge_fg, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, snap.bt_status_label, pal.text1, pal.base1, 2);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 418, snap.bt_stage_detail, pal.text1, pal.base1, 2);

    let mut mac_buf = [0u8; 17];
    let mac_lbl = if snap.bt_mac_valid {
        format_mac_colon(&snap.bt_mac, &mut mac_buf)
    } else if snap.bt_dtb_present {
        "BD_ADDR unset in bootargs"
    } else {
        "DTB unprobed (host)"
    };
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 454, "Bluetooth MAC", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 454, 620, mac_lbl, pal.text0, pal.base1, 2);

    let uart_lbl = if snap.bt_fw_loaded {
        "SE3 UART3 + Cherokee FW OK"
    } else if snap.bt_power_on {
        "SE3 UART3 + RPMh Rails On"
    } else if snap.bt_dtb_present {
        "qcom,qup_uart@0x88c000 (hsuart0)"
    } else {
        "Not probed on host"
    };
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 492, "Transport", pal.text1, pal.base1, 2);
    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 492, 620, uart_lbl, pal.text1, pal.base1, 2);

    // 2. Radio & Protocol Actions (`y = 564` & `y = 668`)
    if let Some((idx, tg)) = find_target_by_action(targets, UiAction::BtToggleRadio) {
        let lbl = if ui.bluetooth.desired_enabled {
            "BT Pref: On"
        } else {
            "BT Pref: Off"
        };
        draw_pill_button(
            surf, tg.x as usize, tg.y as usize, tg.w as usize, tg.h as usize, RADIUS_M, lbl,
            if ui.bluetooth.desired_enabled { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, sc_b)) = find_target_by_action(targets, UiAction::BtScanNow) {
        draw_pill_button(
            surf, sc_b.x as usize, sc_b.y as usize, sc_b.w as usize, sc_b.h as usize, RADIUS_M,
            sc_b.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, disc_b)) = find_target_by_action(targets, UiAction::BtToggleDiscoverable) {
        let lbl = if ui.bluetooth.discoverable { "Discoverable: On" } else { "Discoverable: Off" };
        draw_pill_button(
            surf, disc_b.x as usize, disc_b.y as usize, disc_b.w as usize, disc_b.h as usize, RADIUS_M,
            lbl, if ui.bluetooth.discoverable { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }
    if let Some((idx, hci_b)) = find_target_by_action(targets, UiAction::BtVerifyHciCodec) {
        let lbl = if ui.bluetooth.hci_codec_verified { "H4/HCI Codec OK" } else { hci_b.label };
        draw_pill_button(
            surf, hci_b.x as usize, hci_b.y as usize, hci_b.w as usize, hci_b.h as usize, RADIUS_M,
            lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    // 3. Paired Devices (`y = 776..1420`)
    let mut pbuf = [0u8; 40];
    let p_hdr = format_count_label("Paired Devices (", ui.bluetooth.paired_count(), ")", &mut pbuf);
    draw_string_aa(surf, SCREEN_MARGIN_X + 8, 782, p_hdr, pal.text0, pal.base0, sc);

    if ui.bluetooth.paired_count() == 0 {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 840, CONTENT_W, 200, RADIUS_L, pal.base1, false, false, pal);
        draw_string_centered_aa(surf, 64, 892, 952, 44, "No paired Bluetooth devices", pal.text0, pal.base1, sc);
        draw_string_centered_aa(surf, 64, 952, 952, 40, "Pairing requires WCN3990 HSUART + NVM patch", pal.text1, pal.base1, 2);
    } else {
        let mut row = 0usize;
        for d in ui.bluetooth.devices.iter() {
            if !d.active || row >= 4 {
                continue;
            }
            let ry = 840 + row * 140;
            draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 124, RADIUS_L, pal.base1, false, false, pal);
            let mut nbuf = [0u8; 44];
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 22, truncate_ascii_preview(d.name_str(), 22, &mut nbuf), pal.text0, pal.base1, sc);
            let mut dbuf = [0u8; 17];
            let m_s = format_mac_colon(&d.addr, &mut dbuf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 72, m_s, pal.text1, pal.base1, 2);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 340, ry + 68, 36, d.class.label(), pal.surface_alt, pal.text1, 2);

            if let Some((idx, c_b)) = find_target_by_action(targets, UiAction::BtAttemptConnect(d.id)) {
                draw_pill_button(surf, c_b.x as usize, c_b.y as usize, c_b.w as usize, c_b.h as usize, RADIUS_M, c_b.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            if let Some((idx, u_b)) = find_target_by_action(targets, UiAction::BtUnpairDevice(d.id)) {
                draw_pill_button(surf, u_b.x as usize, u_b.y as usize, u_b.w as usize, u_b.h as usize, RADIUS_M, u_b.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            row += 1;
        }
    }

    // 4. Honest LE Scan Card (`y = 1440..1720`)
    let bt_card_h = if ui.bluetooth.last_scan_count > 0 { 268 } else { 192 };
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1440, CONTENT_W, bt_card_h, RADIUS_L, pal.surface_alt, false, false, pal);
    let mut sb = [0u8; 40];
    let s_lbl = format_count_label("Live BT Scan: ", ui.bluetooth.last_scan_count, " devices discovered", &mut sb);
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1466, s_lbl, pal.text0, pal.surface_alt, sc);
    let bt_det = ui
        .bluetooth
        .last_error
        .or(ui.bluetooth.last_notice)
        .unwrap_or(if snap.bt_driver_ready {
            "WCN3990 H4/HCI ready (HCI_LE_Set_Scan_Enable)"
        } else {
            snap.bt_status_label
        });
    draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1518, bt_det, pal.text1, pal.surface_alt, 2);
    if ui.bluetooth.last_scan_count > 0 {
        let mut srow = 0usize;
        for d in ui.bluetooth.scan_results.iter() {
            if !d.active || srow >= 3 {
                continue;
            }
            let sy = 1564 + srow * 34;
            let mut dbuf = [0u8; 17];
            let m_s = format_mac_colon(&d.addr, &mut dbuf);
            let nm = if d.name_len > 0 { d.name_str() } else { m_s };
            let mut nb = [0u8; 44];
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, sy, truncate_ascii_preview(nm, 20, &mut nb), pal.text0, pal.surface_alt, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, sy, 420, m_s, pal.text1, pal.surface_alt, 2);
            srow += 1;
        }
    } else {
        let mut ab = [0u8; 40];
        draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1568, format_count_label("Scan requests: ", ui.bluetooth.scan_attempts as usize, "", &mut ab), pal.text1, pal.surface_alt, 2);
    }

    draw_string_centered_aa(surf, 80, 1732, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
}

fn render_settings_network<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    sc: usize,
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    match ui.wifi.view {
        WifiView::Overview => {
            // 1. Hardware Discovery & Radio Status Card (`y = 300..540`)
            draw_elevated_card(surf, SCREEN_MARGIN_X, 300, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 326, "WCN3990 / ICNSS Radio", pal.text0, pal.base1, sc);
            let badge_bg = if snap.wifi_driver_ready {
                pal.accent_soft
            } else {
                pal.saffron_soft
            };
            let badge_fg = if snap.wifi_driver_ready {
                pal.accent
            } else {
                pal.saffron
            };
            draw_pill_badge(surf, 760, 324, 42, ui.wifi.phase.label(), badge_bg, badge_fg, 2);

            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 386, snap.wifi_status_label, pal.text1, pal.base1, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 418, snap.wifi_stage_detail, pal.text1, pal.base1, 2);

            let mut mac_buf = [0u8; 17];
            let mac_lbl = if snap.wifi_mac_valid {
                format_mac_colon(&snap.wifi_mac, &mut mac_buf)
            } else if snap.wifi_dtb_present {
                "MAC unset in /chosen/bootargs"
            } else {
                "DTB unprobed (host)"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 454, "Wi-Fi MAC", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 454, 620, mac_lbl, pal.text0, pal.base1, 2);

            let icnss_lbl = if snap.wifi_power_on {
                "icnss@18800000 (RPMh VRM On)"
            } else if snap.wifi_dtb_present {
                "qcom,icnss@18800000"
            } else {
                "Not probed on host"
            };
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 492, "Host Device", pal.text1, pal.base1, 2);
            draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, 492, 620, icnss_lbl, pal.text1, pal.base1, 2);

            // 2. Radio Toggle & Honest Scan Buttons (`y = 564`)
            if let Some((idx, tg)) = find_target_by_action(targets, UiAction::WifiToggleRadio) {
                let lbl = if ui.wifi.desired_enabled {
                    "Wi-Fi Pref: On"
                } else {
                    "Wi-Fi Pref: Off"
                };
                draw_pill_button(
                    surf,
                    tg.x as usize,
                    tg.y as usize,
                    tg.w as usize,
                    tg.h as usize,
                    RADIUS_M,
                    lbl,
                    if ui.wifi.desired_enabled { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            if let Some((idx, sc_b)) = find_target_by_action(targets, UiAction::WifiScanNow) {
                draw_pill_button(
                    surf,
                    sc_b.x as usize,
                    sc_b.y as usize,
                    sc_b.w as usize,
                    sc_b.h as usize,
                    RADIUS_M,
                    sc_b.label,
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            // 3. Saved Networks Header + List (`y = 676..1460`)
            let mut sbuf = [0u8; 40];
            let s_hdr = format_count_label("Saved Networks (", ui.wifi.active_profile_count(), ")", &mut sbuf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 8, 694, s_hdr, pal.text0, pal.base0, sc);
            if let Some((idx, add_b)) = find_target_by_action(targets, UiAction::WifiOpenAddProfile) {
                draw_pill_button(
                    surf,
                    add_b.x as usize,
                    add_b.y as usize,
                    add_b.w as usize,
                    add_b.h as usize,
                    36,
                    add_b.label,
                    ButtonRole::Primary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            if ui.wifi.active_profile_count() == 0 {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 772, CONTENT_W, 200, RADIUS_L, pal.base1, false, false, pal);
                draw_string_centered_aa(surf, 64, 822, 952, 44, "No saved Wi-Fi networks", pal.text0, pal.base1, sc);
                draw_string_centered_aa(surf, 64, 882, 952, 40, "Add an SSID & WPA2/WPA3 profile persisted to netcfg.db", pal.text1, pal.base1, 2);
            } else {
                let mut row = 0usize;
                for p in ui.wifi.profiles.iter() {
                    if !p.active || row >= 5 {
                        continue;
                    }
                    let ry = 772 + row * 140;
                    draw_elevated_card(surf, SCREEN_MARGIN_X, ry, CONTENT_W, 124, RADIUS_L, pal.base1, false, false, pal);
                    let mut nbuf = [0u8; 44];
                    let ssid_pv = truncate_ascii_preview(p.ssid_str(), 22, &mut nbuf);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 22, ssid_pv, pal.text0, pal.base1, sc);
                    let auto_lbl = if p.auto_connect { "Auto-connect" } else { "Manual" };
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, ry + 72, p.security.label(), pal.text1, pal.base1, 2);
                    draw_pill_badge(surf, SCREEN_MARGIN_X + 220, ry + 68, 36, auto_lbl, pal.surface_alt, pal.text1, 2);

                    if let Some((idx, c_b)) = find_target_by_action(targets, UiAction::WifiAttemptConnect(p.id)) {
                        draw_pill_button(surf, c_b.x as usize, c_b.y as usize, c_b.w as usize, c_b.h as usize, RADIUS_M, c_b.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    if let Some((idx, d_b)) = find_target_by_action(targets, UiAction::WifiDeleteProfile(p.id)) {
                        draw_pill_button(surf, d_b.x as usize, d_b.y as usize, d_b.w as usize, d_b.h as usize, RADIUS_M, d_b.label, ButtonRole::Destructive, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    row += 1;
                }
            }

            // 4. Honest Live Scan Status Card (`y = 1488..1760`)
            let wf_card_h = if ui.wifi.last_scan_ap_count > 0 { 268 } else { 192 };
            draw_elevated_card(surf, SCREEN_MARGIN_X, 1488, CONTENT_W, wf_card_h, RADIUS_L, pal.surface_alt, false, false, pal);
            let mut sc_buf = [0u8; 40];
            let sc_cnt = format_count_label("Live AP Scan: ", ui.wifi.last_scan_ap_count, " networks found", &mut sc_buf);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1514, sc_cnt, pal.text0, pal.surface_alt, sc);
            let detail = ui
                .wifi
                .last_error
                .or(ui.wifi.last_notice)
                .unwrap_or(if snap.wifi_driver_ready {
                    "WCN3990 radio ready for 802.11 scan"
                } else {
                    snap.wifi_status_label
                });
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1566, detail, pal.text1, pal.surface_alt, 2);
            if ui.wifi.last_scan_ap_count > 0 {
                let mut srow = 0usize;
                for ap in ui.wifi.scan_results.iter() {
                    if !ap.active || srow >= 3 {
                        continue;
                    }
                    let sy = 1612 + srow * 34;
                    let mut nb = [0u8; 44];
                    let ssid_lbl = if ap.ssid_len > 0 { ap.ssid_str() } else { "<hidden SSID>" };
                    draw_string_aa(surf, SCREEN_MARGIN_X + 28, sy, truncate_ascii_preview(ssid_lbl, 22, &mut nb), pal.text0, pal.surface_alt, 2);
                    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 28, sy, 320, ap.security.label(), pal.text1, pal.surface_alt, 2);
                    srow += 1;
                }
            } else {
                let mut at_buf = [0u8; 40];
                let at_lbl = format_count_label("Scan requests: ", ui.wifi.scan_attempts as usize, "", &mut at_buf);
                draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1616, at_lbl, pal.text1, pal.surface_alt, 2);
            }

            draw_string_centered_aa(surf, 80, 1776, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
        }
        WifiView::AddProfile => {
            for (idx, &t) in targets.iter().enumerate() {
                match t.action {
                    UiAction::WifiSetField(f) => {
                        let active = ui.wifi.active_field == f;
                        let bg = if active { pal.accent_soft } else { pal.base1 };
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, bg, cap == Some(idx), active, pal);
                        if active {
                            draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 3, pal.border_focus);
                        }
                        draw_string_aa(surf, t.x as usize + 24, t.y as usize + 16, f.label(), if active { pal.accent } else { pal.text1 }, bg, 2);
                        let raw = ui.wifi.draft_field_str(f);
                        if raw.is_empty() && !active {
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 56, "Tap to type...", pal.text1, bg, 2);
                        } else {
                            let mut fb = [0u8; 44];
                            let val = format_text_with_cursor(raw, active, 32, &mut fb);
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 54, val, pal.text0, bg, 2);
                        }
                    }
                    UiAction::WifiCycleSecurity => {
                        let mut sb = [0u8; 40];
                        let mut pos = 0usize;
                        for seg in ["Security: ", ui.wifi.draft_security.label()] {
                            for &b in seg.as_bytes() {
                                if pos < sb.len() {
                                    sb[pos] = b;
                                    pos += 1;
                                }
                            }
                        }
                        let lbl = core::str::from_utf8(&sb[..pos]).unwrap_or("Security");
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::WifiToggleAutoConnect => {
                        let lbl = if ui.wifi.draft_auto_connect { "Auto-Connect: On" } else { "Auto-Connect: Off" };
                        draw_pill_button(
                            surf,
                            t.x as usize,
                            t.y as usize,
                            t.w as usize,
                            t.h as usize,
                            RADIUS_M,
                            lbl,
                            if ui.wifi.draft_auto_connect { ButtonRole::Primary } else { ButtonRole::Secondary },
                            cap == Some(idx),
                            k_focus == Some(idx),
                            2,
                            pal,
                        );
                    }
                    UiAction::WifiCancelAddProfile => {
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::WifiSaveProfile => {
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    _ => {}
                }
            }
            if !ui.wifi.draft_security.requires_psk() {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 556, CONTENT_W, 112, RADIUS_M, pal.surface_alt, false, false, pal);
                draw_string_aa(surf, SCREEN_MARGIN_X + 24, 594, "Open network selected (no passphrase required)", pal.text1, pal.surface_alt, 2);
            }
            let msg = ui.wifi.last_error.unwrap_or(ui.status_banner);
            let msg_col = if ui.wifi.last_error.is_some() { pal.alert } else { pal.text1 };
            draw_string_centered_aa(surf, 64, 836, 952, 44, msg, msg_col, pal.base0, 2);
            render_text_keyboard(surf, ui, targets, pal);
        }
    }
}

fn render_about<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(surf, ui.screen.title(ui.locale()), None, ui, pal);

    // Centered clean product identity card (`y = 200..556`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 200, CONTENT_W, 356, RADIUS_XL, pal.base1, false, false, pal);
    draw_app_icon(surf, (HANOIP_WIDTH - 132) / 2, 240, 132, AppIconKind::AboutIndOs, pal);
    draw_string_centered_aa(surf, 200, 388, 680, 56, "Ind OS", pal.text0, pal.base1, ui.text_scale().heading_scale());
    draw_pill_badge(surf, 434, 464, 44, "Version 0.1", pal.saffron_soft, pal.saffron, 2);

    // Grouped friendly hardware identity rows (`y = 596..1044`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 596, CONTENT_W, 448, RADIUS_L, pal.base1, false, false, pal);
    let specs = [
        ("Device", "Motorola Moto G60"),
        ("Platform", "Snapdragon 732G (SM7150)"),
        ("Display", "1080 x 2460 IPS LCD"),
        ("Build", snap.build_hash),
    ];
    for (i, &(k, v)) in specs.iter().enumerate() {
        let ry = 596 + i * 112;
        draw_string_aa(surf, 68, ry + 38, k, pal.text0, pal.base1, 2);
        let vw = crate::ui::font::measure_str_px(v, 2);
        draw_string_aa(surf, (SCREEN_MARGIN_X + CONTENT_W).saturating_sub(vw + 36), ry + 38, v, pal.text1, pal.base1, 2);
        if i < 3 {
            surf.fill_rect(68, ry + 111, CONTENT_W - 64, 1, pal.border_subtle);
        }
    }

    // Separate Developer Details link card (`targets[4]`)
    let dev_btn = targets[4];
    let pressed = ui.captured_target_idx == Some(4);
    let focused = ui.pointer_k58 && ui.focus_idx == 4;
    draw_elevated_card(
        surf, dev_btn.x as usize, dev_btn.y as usize, dev_btn.w as usize, dev_btn.h as usize,
        RADIUS_L, pal.base1, pressed, focused, pal,
    );
    draw_string_aa(
        surf, dev_btn.x as usize + 32, dev_btn.y as usize + 40, dev_btn.label,
        pal.accent, if pressed { pal.accent_soft } else { pal.base1 }, ui.text_scale().body_scale(),
    );
    draw_icon(surf, dev_btn.x as usize + dev_btn.w as usize - 54, dev_btn.y as usize + 44, 26, IconKind::ChevronRight, pal.accent);
}

fn render_diagnostics<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        "Developer Diagnostics",
        Some(if ui.diag_ufs_page {
            if snap.ufs_rw_persistent {
                "UFS registers, partition bounds & memory map"
            } else {
                "UFS U0-B DMA & memory map (Read-Only)"
            }
        } else {
            "Storage, Write Guard, Touch & SoC telemetry"
        }),
        ui,
        pal,
    );

    if !ui.is_scope_enforced(ConsentScope::DevDiagnostics) {
        draw_elevated_card(surf, SCREEN_MARGIN_X, 260, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
        draw_pill_badge(surf, SCREEN_MARGIN_X + 32, 292, 48, "Access Revoked", pal.alert, pal.on_accent, 2);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 360, "Developer Telemetry View is revoked in Privacy & Consents", pal.text0, pal.base1, 2);
        draw_string_aa(surf, SCREEN_MARGIN_X + 32, 412, "SoC registers, SPI RX buffers, and HW reprobe are blocked", pal.text1, pal.base1, 2);
        return;
    }

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    for idx in 4..targets.len().min(7) {
        let t = targets[idx];
        let role = if ui.diag_ufs_page {
            if idx == 6 { ButtonRole::Primary } else { ButtonRole::Secondary }
        } else if idx == 4 {
            ButtonRole::Primary
        } else {
            ButtonRole::Secondary
        };
        draw_pill_button(
            surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label,
            role, cap == Some(idx), k_focus == Some(idx), 2, pal,
        );
    }

    if ui.diag_ufs_page {
        render_diagnostics_ufs_u0b(surf, ui, snap, pal);
        return;
    }

    let mut b_up = [0u8; 20];
    let mut b_blk = [0u8; 20];
    let mut b_pid = [0u8; 10];
    let mut b_fw = [0u8; 10];
    let mut b_core = [0u8; 10];
    let mut b_prt = [0u8; 10];
    let mut b_ok = [0u8; 20];
    let mut b_err = [0u8; 20];
    let mut b_edg = [0u8; 20];
    let mut b_lx = [0u8; 20];
    let mut b_ly = [0u8; 20];
    let mut b_f3 = [0u8; 24];
    let mut b_r24 = [0u8; 24];
    let mut b_r22 = [0u8; 24];
    let mut b_r21 = [0u8; 24];
    let mut b_ram = [0u8; 20];
    let mut b_frq = [0u8; 20];
    let mut b_tck = [0u8; 20];
    let mut b_diag = [0u8; 64];

    // Panel 1 (`y = 304..872`, h=568): UFS Storage, Persistence, Partition Policy & Write Guard
    draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 568, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 322, "UFS Storage, Persistence & Write Guard", pal.accent, pal.base1, 2);
    let (src_badge, src_fg) = if snap.ufs_data_live && snap.ufs_rw_persistent {
        ("LIVE HW: RW GPT", pal.ok)
    } else if snap.ufs_data_live && snap.ufs_probed_ok {
        ("LIVE HW: RO GUARD", pal.warn)
    } else if snap.ufs_data_live {
        ("LIVE HW: GATED", pal.warn)
    } else if snap.ufs_probed_ok {
        ("CACHED PROBE", pal.warn)
    } else {
        ("HW UNAVAILABLE", pal.warn)
    };
    let src_w = crate::ui::font::measure_str_px(src_badge, 2) + 28;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(src_w),
        316,
        34,
        src_badge,
        pal.surface_alt,
        src_fg,
        2,
    );

    // A. UFS Status
    let ufs_ver_maj = (snap.ufs_ver >> 8) & 0xFF;
    let ufs_ver_min = (snap.ufs_ver >> 4) & 0x0F;
    let ufs_dp = (snap.ufs_hcs & 1) != 0;
    let ufs_hce_on = (snap.ufs_hce & 1) != 0;
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if !snap.ufs_data_live && !snap.ufs_probed_ok {
            f.push_str(snap.ufs_handoff_label);
        } else {
            f.push_str(if snap.ufs_rw_persistent { "RW ACTIVE | " } else if snap.ufs_probed_ok { "RO PROBE  | " } else { "GATED     | " });
            f.push_str("UFSHCI ");
            f.push_u64(ufs_ver_maj as u64);
            f.push_byte(b'.');
            f.push_u64(ufs_ver_min as u64);
            f.push_str(" HCE=");
            f.push_u64(u64::from(ufs_hce_on));
            f.push_str(" DP=");
            f.push_u64(u64::from(ufs_dp));
        }
        draw_mono_string(surf, 60, 368, "UFS STATUS:", pal.text1, 2);
        draw_mono_string(
            surf,
            232,
            368,
            f.finish(),
            if snap.ufs_rw_persistent || snap.ufs_probed_ok { pal.ok } else { pal.warn },
            2,
        );
    }
    draw_mono_string(surf, 60, 408, "OWNER/SRC :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str(snap.ufs_ownership_label);
        f.push_str(if snap.ufs_data_live { " [LIVE MMIO]" } else { " [NO HW IO]" });
        draw_mono_string(
            surf,
            232,
            408,
            f.finish(),
            if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
            2,
        );
    }

    // B. Persistence Posture
    let boot_num = snap.ufs_persist_boot_count.max(ui.persisted_boot_count);
    let persist_ok = snap.persist_mounted
        && ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent;
    draw_mono_string(surf, 60, 452, "PERSIST   :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if persist_ok {
            f.push_str("IndFS Active | Boot #");
            f.push_u64(boot_num.max(1));
            f.push_str(if snap.persist_restored_existing {
                " | Restored"
            } else {
                " | Fresh Format"
            });
        } else if ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent {
            f.push_str("Posture=IndFS (Mount Pending)");
        } else {
            f.push_str("RAM-Only Fallback (Volatile, 0 Saved)");
        }
        draw_mono_string(
            surf,
            232,
            452,
            f.finish(),
            if persist_ok { pal.ok } else { pal.warn },
            2,
        );
    }
    draw_mono_string(surf, 60, 492, "RETENTION :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str(ui.settings.persistence_posture().short_label());
        f.push_str(" | Saves:");
        f.push_u64(ui.persist_save_seq as u64);
        f.push_str(" | ");
        f.push_str(snap.ufs_persist_note);
        draw_mono_string(surf, 232, 492, f.finish(), pal.text0, 2);
    }

    // C. Partition Protection Policy
    surf.fill_rect(60, 536, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 550, "ALLOW PART:", pal.text1, 2);
    draw_mono_string(surf, 232, 550, "indos_persist, kpan, last_parti* (>=2MiB)", pal.ok, 2);
    draw_mono_string(surf, 60, 590, "DENY PART :", pal.text1, 2);
    draw_mono_string(surf, 232, 590, "*_b SlotB, xbl/abl, modemst, persist, meta", pal.alert, 2);
    draw_mono_string(surf, 60, 630, "POLICY    :", pal.text1, 2);
    draw_mono_string(
        surf,
        232,
        630,
        if snap.ufs_rw_persistent {
            "Partition-Scoped LBA Clamp (Non-SlotB Only)"
        } else {
            "Fail-Closed Read-Only Guard (0 NAND Writes)"
        },
        if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
        2,
    );

    // D. Write Guard / FLASH GUARD
    surf.fill_rect(60, 674, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 688, "FLASH GRD :", pal.text1, 2);
    let (fg_lbl, fg_col) = if snap.ufs_rw_persistent && !snap.ufs_ro_guard {
        ("SCOPED RW ARMED (BOUNDED)", pal.ok)
    } else if snap.ufs_ro_guard {
        ("LOCKED RO GUARD (0 WRITES)", pal.warn)
    } else {
        ("FAULT / UNVERIFIED GUARD", pal.alert)
    };
    draw_mono_string(surf, 232, 688, fg_lbl, fg_col, 2);

    draw_mono_string(surf, 60, 728, "ALLOW SCP :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if snap.ufs_rw_persistent {
            let pname = core::str::from_utf8(&snap.ufs_persist_part_name[..snap.ufs_persist_part_name_len]).unwrap_or("part");
            f.push_str("LUN");
            f.push_u64(snap.ufs_persist_lun as u64);
            f.push_byte(b' ');
            f.push_str(pname);
            f.push_str(" [");
            f.push_u64(snap.ufs_persist_start_lba);
            f.push_str("..");
            f.push_u64(snap.ufs_persist_start_lba.saturating_add(snap.ufs_persist_blocks));
            f.push_str("] (");
            f.push_u64(snap.ufs_persist_blocks);
            f.push_str(" blks)");
        } else {
            f.push_str("NONE (All Physical Writes Blocked)");
        }
        draw_mono_string(surf, 232, 728, f.finish(), if snap.ufs_rw_persistent { pal.ok } else { pal.warn }, 2);
    }

    draw_mono_string(surf, 60, 768, "DENY SCP  :", pal.text1, 2);
    draw_mono_string(surf, 232, 768, "All other LUNs & LBAs outside target scope", pal.text0, 2);

    draw_mono_string(surf, 60, 812, "UFS I/O   :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str("WR:");
        f.push_u64(snap.ufs_persist_writes as u64);
        f.push_str(" SYNC:");
        f.push_u64(snap.ufs_persist_syncs as u64);
        f.push_str(" BLK:");
        f.push_u64(snap.ufs_blocked_writes as u64);
        f.push_str(" DSI:");
        f.push_str(if snap.display_verified { "OK" } else { "PEND" });
        draw_mono_string(surf, 232, 812, f.finish(), pal.text0, 2);
    }

    // Panel 2 (`y = 888..1204`, h=316): Touch IC & Build Provenance (`ILI7807S`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 888, CONTENT_W, 316, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 906, "Touch IC & Build Provenance (ILI7807S)", pal.accent, pal.base1, 2);
    draw_mono_string(surf, 60, 948, "BUILD :", pal.text1, 2);
    draw_mono_string(surf, 180, 948, snap.build_hash, pal.text0, 2);
    draw_mono_string(surf, 480, 948, "FW SHA:", pal.text1, 2);
    draw_mono_string(surf, 610, 948, snap.fw_sha_short, pal.ok, 2);
    draw_mono_string(surf, 60, 988, "STAGE :", pal.text1, 2);
    draw_mono_string(surf, 180, 988, snap.touch_stage, if snap.touch_ap_ready { pal.ok } else { pal.alert }, 2);
    draw_mono_string(surf, 560, 988, "UP:", pal.text1, 2);
    draw_mono_string(surf, 620, 988, format_u64_buf(snap.bytes_uploaded as u64, &mut b_up), pal.ok, 2);
    draw_mono_string(surf, 790, 988, "B:", pal.text1, 2);
    draw_mono_string(surf, 830, 988, format_u64_buf(snap.blocks_uploaded as u64, &mut b_blk), pal.ok, 2);
    draw_mono_string(surf, 60, 1028, "NOTE  :", pal.text1, 2);
    draw_mono_string(surf, 180, 1028, snap.touch_note, pal.text0, 2);
    draw_mono_string(surf, 60, 1068, "PID   :", pal.text1, 2);
    draw_mono_string(surf, 180, 1068, format_hex32_buf(snap.chip_pid as u64, &mut b_pid), pal.ok, 2);
    draw_mono_string(surf, 480, 1068, "FW VER:", pal.text1, 2);
    draw_mono_string(surf, 610, 1068, format_hex32_buf(snap.fw_ver as u64, &mut b_fw), pal.text0, 2);
    draw_mono_string(surf, 60, 1108, "CORE  :", pal.text1, 2);
    draw_mono_string(surf, 180, 1108, format_hex32_buf(snap.core_ver as u64, &mut b_core), pal.text0, 2);
    draw_mono_string(surf, 480, 1108, "PROTO :", pal.text1, 2);
    draw_mono_string(surf, 610, 1108, format_hex32_buf(snap.proto_ver as u64, &mut b_prt), pal.text0, 2);
    draw_mono_string(surf, 60, 1148, "RX F3 :", pal.text1, 2);
    draw_mono_string(surf, 180, 1148, format_bytes_hex_buf(&snap.rx_f3, &mut b_f3), pal.accent, 2);
    draw_mono_string(surf, 480, 1148, "RX 24 :", pal.text1, 2);
    draw_mono_string(surf, 610, 1148, format_bytes_hex_buf(&snap.rx_24[..4], &mut b_r24), pal.text0, 2);

    // Panel 3 (`y = 1220..1744`, h=524): SoC Resources, Interrupts & Sensors
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1220, CONTENT_W, 524, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 1238, "SoC Resources, Interrupts & Sensors", pal.accent, pal.base1, 2);
    draw_mono_string(surf, 60, 1280, "PKT OK:", pal.text1, 2);
    draw_mono_string(surf, 190, 1280, format_u64_buf(snap.pkt_ok as u64, &mut b_ok), pal.ok, 2);
    draw_mono_string(surf, 390, 1280, "ERR:", pal.text1, 2);
    draw_mono_string(surf, 470, 1280, format_u64_buf(snap.pkt_err as u64, &mut b_err), if snap.pkt_err == 0 { pal.ok } else { pal.alert }, 2);
    draw_mono_string(surf, 640, 1280, "EDGES:", pal.text1, 2);
    draw_mono_string(surf, 760, 1280, format_u64_buf(snap.int9_edges as u64, &mut b_edg), pal.ok, 2);
    draw_mono_string(surf, 60, 1320, "LAST X:", pal.text1, 2);
    draw_mono_string(surf, 190, 1320, format_u64_buf(snap.last_touch_x as u64, &mut b_lx), pal.text0, 2);
    draw_mono_string(surf, 390, 1320, "Y:", pal.text1, 2);
    draw_mono_string(surf, 440, 1320, format_u64_buf(snap.last_touch_y as u64, &mut b_ly), pal.text0, 2);
    draw_mono_string(surf, 640, 1320, if snap.last_touch_down { "DOWN" } else { "UP" }, pal.ok, 2);
    draw_mono_string(surf, 760, 1320, if snap.gic_live { "GIC:OK" } else { "GIC:WT" }, if snap.gic_live { pal.ok } else { pal.warn }, 2);

    draw_mono_string(surf, 60, 1360, "DTB RAM:", pal.text1, 2);
    draw_mono_string(surf, 200, 1360, format_u64_buf(snap.total_ram_mb, &mut b_ram), pal.text0, 2);
    draw_mono_string(surf, 330, 1360, "MB", pal.text1, 2);
    draw_mono_string(surf, 440, 1360, "CNTFRQ:", pal.text1, 2);
    draw_mono_string(surf, 580, 1360, format_u64_buf(snap.cntfrq_hz, &mut b_frq), pal.text0, 2);
    draw_mono_string(surf, 60, 1400, "TICKS :", pal.text1, 2);
    draw_mono_string(surf, 190, 1400, format_u64_buf(snap.irq_ticks, &mut b_tck), pal.ok, 2);
    draw_mono_string(surf, 440, 1400, "CAP/PL/SM:", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_u64(snap.cap_irq_events as u64);
        f.push_byte(b'/');
        f.push_u64(snap.cap_poll_events as u64);
        f.push_byte(b'/');
        f.push_u64(snap.sim_events as u64);
        draw_mono_string(surf, 620, 1400, f.finish(), pal.text0, 2);
    }

    draw_mono_string(surf, 60, 1440, "KEYS  :", pal.text1, 2);
    draw_mono_string(surf, 190, 1440, if snap.k58 == 0 { "K58=0" } else { "K58=1" }, pal.text0, 2);
    draw_mono_string(surf, 320, 1440, if snap.vol_down == 0 { "V-=0" } else { "V-=1" }, pal.text0, 2);
    draw_mono_string(surf, 440, 1440, if snap.vol_up == 0 { "V+=0" } else { "V+=1" }, pal.text0, 2);
    draw_mono_string(surf, 560, 1440, "RX22:", pal.text1, 2);
    draw_mono_string(surf, 660, 1440, format_bytes_hex_buf(&snap.rx_22[..4], &mut b_r22), pal.text0, 2);

    draw_mono_string(surf, 60, 1480, "HAL   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1480, if snap.variant_ice_exit { "geni_spi+ilitek (V1 ICE)" } else { "geni_spi+ilitek (V2)" }, pal.text1, 2);

    let mut b_spmi = [0u8; 10];
    let mut b_usb = [0u8; 10];
    let mut b_tmp = [0u8; 12];
    draw_mono_string(surf, 60, 1524, "SPMI  :", pal.text1, 2);
    draw_mono_string(surf, 190, 1524, snap.spmi_status_label, if snap.spmi_probed_ok { pal.ok } else { pal.warn }, 2);
    if snap.spmi_probed_ok {
        draw_mono_string(surf, 680, 1524, format_hex32_buf(snap.spmi_arb_ver as u64, &mut b_spmi), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1564, "TSENS :", pal.text1, 2);
    draw_mono_string(surf, 190, 1564, snap.tsens_status_label, if snap.tsens_probed_ok { pal.ok } else { pal.warn }, 2);
    if let Some(deci) = snap.tsens0_deci_c {
        draw_mono_string(surf, 680, 1564, format_deci_c_buf(deci, &mut b_tmp), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1604, "USB   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1604, snap.usb_dwc3_status_label, if snap.usb_dwc3_probed_ok { pal.ok } else { pal.warn }, 2);
    if snap.usb_dwc3_probed_ok {
        draw_mono_string(surf, 680, 1604, format_hex32_buf(snap.usb_dwc3_id as u64, &mut b_usb), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1644, "RTC   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1644, snap.pm6150_rtc_status, if snap.wall_source.is_valid_wall_clock() { pal.ok } else { pal.warn }, 2);

    draw_mono_string(surf, 60, 1684, "RX 21 :", pal.text1, 2);
    draw_mono_string(surf, 190, 1684, format_bytes_hex_buf(&snap.rx_21[..4], &mut b_r21), pal.text0, 2);

    // Panel 4 (`y = 1760..2238`, h=478): UFS Register Snapshot & Wireless Radio Probes
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1760, CONTENT_W, 478, RADIUS_L, pal.base1, false, false, pal);
    let ufs_p4_title = if snap.ufs_rw_persistent {
        "UFS Registers (Scoped RW) & Wireless"
    } else if snap.ufs_data_live {
        "UFS U0 Registers (Read-Only) & Wireless"
    } else {
        "UFS Registers (Unavailable) & Wireless"
    };
    draw_string_aa(surf, 60, 1778, ufs_p4_title, pal.accent, pal.base1, 2);
    let dtbo_tag = if snap.ufs_dtbo_merged { "DTBO:MERGED" } else { "DT:BASE/NO-DTBO" };
    let dtbo_w = crate::ui::font::measure_str_px(dtbo_tag, 2) + 28;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(dtbo_w),
        1772,
        34,
        dtbo_tag,
        pal.surface_alt,
        if snap.ufs_dtbo_merged { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(surf, 60, 1824, "HANDOFF:", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        1824,
        snap.ufs_handoff_label,
        if snap.ufs_probed_ok { pal.ok } else { pal.warn },
        2,
    );

    let reg_rows = [
        (1868usize, "GDSC:", snap.ufs_gdsc_reg, "CLKS:", snap.ufs_clk_mask as u32, "RST:", snap.ufs_tlmm_rst),
        (1912usize, "HCE:", snap.ufs_hce, "HCS:", snap.ufs_hcs, "VER:", snap.ufs_ver),
        (1956usize, "CAP:", snap.ufs_cap, "UTL:", snap.ufs_utrlba, "RSR:", snap.ufs_utrlrsr),
        (2000usize, "IS :", snap.ufs_is, "DME:", snap.ufs_uecdme, "TM :", snap.ufs_utmrlrsr),
    ];
    let mut b_hx = [0u8; 10];
    for &(ry, l1, v1, l2, v2, l3, v3) in reg_rows.iter() {
        draw_mono_string(surf, 60, ry, l1, pal.text1, 2);
        draw_mono_string(surf, 162, ry, format_hex32_buf(v1 as u64, &mut b_hx), pal.text0, 2);
        draw_mono_string(surf, 386, ry, l2, pal.text1, 2);
        draw_mono_string(surf, 488, ry, format_hex32_buf(v2 as u64, &mut b_hx), pal.text0, 2);
        draw_mono_string(surf, 712, ry, l3, pal.text1, 2);
        draw_mono_string(surf, 804, ry, format_hex32_buf(v3 as u64, &mut b_hx), pal.text0, 2);
    }

    surf.fill_rect(60, 2052, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 2064, "WIFI  :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2064,
        snap.wifi_status_label,
        if snap.wifi_driver_ready { pal.ok } else { pal.warn },
        2,
    );
    let mut mac_w = [0u8; 17];
    let mut mac_b = [0u8; 17];
    draw_mono_string(surf, 60, 2096, "W-IPC :", pal.text1, 2);
    draw_mono_string(surf, 196, 2096, snap.wifi_stage_detail, pal.text0, 2);
    draw_mono_string(surf, 60, 2128, "BT    :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2128,
        snap.bt_status_label,
        if snap.bt_driver_ready { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(surf, 60, 2160, "BT-HW :", pal.text1, 2);
    draw_mono_string(surf, 196, 2160, snap.bt_stage_detail, pal.text0, 2);
    draw_mono_string(surf, 60, 2192, "RPMH  :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2192,
        snap.wireless_power_summary,
        if snap.wifi_power_on || snap.bt_power_on { pal.ok } else { pal.text1 },
        2,
    );
    let _ = (&mut mac_w, &mut mac_b);
    let _ = sc;
}

struct FixedDiagBuf<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> FixedDiagBuf<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    fn push_byte(&mut self, b: u8) {
        if self.len < self.buf.len() {
            self.buf[self.len] = b;
            self.len += 1;
        }
    }

    fn push_str(&mut self, s: &str) {
        for &b in s.as_bytes() {
            self.push_byte(b);
        }
    }

    fn push_u64(&mut self, v: u64) {
        let mut ub = [0u8; 20];
        self.push_str(format_u64_buf(v, &mut ub));
    }

    fn push_hex_compact(&mut self, v: u64) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let hi = (v >> 32) as u32;
        if hi == 0 {
            let mut hx = [0u8; 10];
            self.push_str(format_hex32_buf(v, &mut hx));
            return;
        }
        self.push_str("0x");
        let mut started = false;
        for i in 0..8 {
            let nib = ((hi >> ((7 - i) * 4)) & 0xF) as usize;
            if nib != 0 || started {
                self.push_byte(HEX[nib]);
                started = true;
            }
        }
        self.push_byte(b'_');
        for i in 0..8 {
            let nib = ((v >> ((7 - i) * 4)) & 0xF) as usize;
            self.push_byte(HEX[nib]);
        }
    }

    fn push_size_human(&mut self, size: u64) {
        if size >= (1 << 20) {
            self.push_u64(size >> 20);
            self.push_byte(b'M');
        } else {
            self.push_u64(size >> 10);
            self.push_byte(b'K');
        }
    }

    fn finish(self) -> &'a str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

fn format_dma_flags_line(flags: u8, buf: &mut [u8; 42]) -> &str {
    let mut f = FixedDiagBuf::new(buf);
    let yn = |mask: u8| if (flags & mask) != 0 { "Y" } else { "N" };
    f.push_str("1K:");
    f.push_str(yn(DMA_FLAG_ALIGNED_1K));
    f.push_str(" RAM:");
    f.push_str(yn(DMA_FLAG_IN_RAM));
    f.push_str(" RSV:");
    f.push_str(yn(DMA_FLAG_IN_RSV));
    f.push_str(" KMAP:");
    f.push_str(yn(DMA_FLAG_IN_KMAP));
    f.push_str(" AL:");
    f.push_str(yn(DMA_FLAG_IN_ALLOC));
    f.push_str(" DRF:");
    f.push_str(if (flags & DMA_FLAG_UNSAFE_DEREF) != 0 { "NO" } else { "OK" });
    f.finish()
}

fn format_rsv_line<'a>(
    base: u64,
    size: u64,
    flags: Option<u8>,
    lbl: &[u8; 24],
    lbl_len: u8,
    none_msg: &'a str,
    buf: &'a mut [u8; 42],
) -> &'a str {
    if size == 0 {
        return none_msg;
    }
    let mut f = FixedDiagBuf::new(buf);
    if let Some(fl) = flags {
        let tag = if (fl & DMA_FLAG_RSV_MEMRESERVE) != 0 {
            "MR "
        } else if (fl & DMA_FLAG_RSV_NOMAP) != 0 {
            "NM "
        } else {
            "MP "
        };
        f.push_str(tag);
    }
    f.push_hex_compact(base);
    f.push_str("..");
    f.push_hex_compact(base.saturating_add(size));
    let name = fixed_ascii_str(lbl, lbl_len);
    if !name.is_empty() {
        f.push_byte(b' ');
        f.push_str(name);
    }
    f.finish()
}

fn format_bank_row<'a>(idx: Option<usize>, base: u64, size: u64, buf: &'a mut [u8; 48]) -> &'a str {
    if size == 0 {
        return "NONE";
    }
    let mut f = FixedDiagBuf::new(buf);
    if let Some(i) = idx {
        f.push_byte(b'0' + ((i / 10) as u8));
        f.push_byte(b'0' + ((i % 10) as u8));
        f.push_str(": ");
    }
    f.push_hex_compact(base);
    f.push_str("..");
    f.push_hex_compact(base.saturating_add(size));
    f.push_str(" (");
    f.push_size_human(size);
    f.push_byte(b')');
    f.finish()
}

fn render_diagnostics_ufs_u0b<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    pal: &ThemePalette,
) {
    let mut b_hx = [0u8; 10];
    let mut b64 = [0u8; 19];
    let mut b_line = [0u8; 42];
    let mut b_bank = [0u8; 48];

    // Card A (`y = 304..818`, h=514): Live UFSHCI Registers & Ownership Verdict
    draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 514, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(
        surf,
        56,
        320,
        if snap.ufs_rw_persistent {
            "UFS Registers (Scoped RW Armed)"
        } else {
            "UFS U0-B Registers (0 Writes)"
        },
        pal.accent,
        pal.base1,
        2,
    );
    let q_ok = (snap.ufs_hce & 1) != 0 && snap.ufs_utrldbr == 0 && snap.ufs_utmrldbr == 0 && snap.ufs_probed_ok;
    let q_w = crate::ui::font::measure_str_px(snap.ufs_queue_label, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(q_w),
        314,
        34,
        snap.ufs_queue_label,
        pal.surface_alt,
        if q_ok { pal.ok } else { pal.warn },
        2,
    );

    let reg_pairs = [
        ("UTRLBA  :", snap.ufs_utrlba, "UTRLBAU :", snap.ufs_utrlbau),
        ("UTRLRSR :", snap.ufs_utrlrsr, "UTRLDBR :", snap.ufs_utrldbr),
        ("UTRLCNR :", snap.ufs_utrlcnr, "HCE     :", snap.ufs_hce),
        ("UTMRLBA :", snap.ufs_utmrlba, "UTMRLBAU:", snap.ufs_utmrlbau),
        ("UTMRLRSR:", snap.ufs_utmrlrsr, "UTMRLDBR:", snap.ufs_utmrldbr),
        ("HCS     :", snap.ufs_hcs, "IS      :", snap.ufs_is),
        ("IE      :", snap.ufs_ie, "VER     :", snap.ufs_ver),
        ("CAP     :", snap.ufs_cap, "GDSC    :", snap.ufs_gdsc_reg),
        ("UECPA   :", snap.ufs_uecpa, "UECDL   :", snap.ufs_uecdl),
        ("UECN    :", snap.ufs_uecn, "UECT    :", snap.ufs_uect),
        ("UECDME  :", snap.ufs_uecdme, "CLKS    :", snap.ufs_clk_mask as u32),
        ("RST_CTL :", snap.ufs_tlmm_rst_ctl, "RST_IO  :", snap.ufs_tlmm_rst),
        ("HCPID   :", snap.ufs_hcpid, "HCMID   :", snap.ufs_hcmid),
    ];
    for (row_idx, &(l1, v1, l2, v2)) in reg_pairs.iter().enumerate() {
        let ry = 362 + row_idx * 34;
        if row_idx == 2 && !snap.ufs_utrlcnr_supported {
            draw_mono_string(surf, 56, ry, "0x64 RSV:", pal.text1, 2);
            draw_mono_string(surf, 236, ry, "UNSUP (VER<3.0)", pal.text1, 2);
        } else {
            draw_mono_string(surf, 56, ry, l1, pal.text1, 2);
            draw_mono_string(surf, 236, ry, format_hex32_buf(v1 as u64, &mut b_hx), pal.text0, 2);
        }
        draw_mono_string(surf, 548, ry, l2, pal.text1, 2);
        draw_mono_string(surf, 728, ry, format_hex32_buf(v2 as u64, &mut b_hx), pal.text0, 2);
    }

    // Card B (`y = 832..1372`, h=540): 64-bit UTRL/UTMRL DMA classification, reserved bounds & TTBR1 window
    draw_elevated_card(surf, SCREEN_MARGIN_X, 832, CONTENT_W, 540, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 848, "UTRL / UTMRL 64-bit DMA & Bounds", pal.accent, pal.base1, 2);
    let iommu_tag = if snap.ufs_dt_iommus { "IOMMU:PRESENT" } else { "IOMMU:NONE (1:1 PA)" };
    let iommu_w = crate::ui::font::measure_str_px(iommu_tag, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(iommu_w),
        842,
        34,
        iommu_tag,
        pal.surface_alt,
        if snap.ufs_dt_iommus { pal.warn } else { pal.ok },
        2,
    );

    let utrl_64 = ((snap.ufs_utrlbau as u64) << 32) | (snap.ufs_utrlba as u64);
    let utmrl_64 = ((snap.ufs_utmrlbau as u64) << 32) | (snap.ufs_utmrlba as u64);
    draw_mono_string(surf, 56, 890, "UTRL64 :", pal.text1, 2);
    draw_mono_string(surf, 212, 890, format_hex64_buf(utrl_64, &mut b64), pal.text0, 2);
    draw_mono_string(surf, 592, 890, snap.ufs_utrl_class_label, pal.warn, 2);

    draw_mono_string(surf, 56, 926, "U_FLAGS:", pal.text1, 2);
    draw_mono_string(surf, 212, 926, format_dma_flags_line(snap.ufs_utrl_flags_mask, &mut b_line), pal.text0, 2);

    draw_mono_string(surf, 56, 962, "U_BANK :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        962,
        format_bank_row(None, snap.ufs_utrl_ram_base, snap.ufs_utrl_ram_size, &mut b_bank),
        pal.text0,
        2,
    );

    draw_mono_string(surf, 56, 998, "U_RSV  :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        998,
        format_rsv_line(
            snap.ufs_utrl_rsv_base,
            snap.ufs_utrl_rsv_size,
            if (snap.ufs_utrl_flags_mask & DMA_FLAG_IN_RSV) != 0 {
                Some(snap.ufs_utrl_flags_mask)
            } else {
                None
            },
            &snap.ufs_utrl_rsv_label,
            snap.ufs_utrl_rsv_label_len,
            "NONE (UNRESERVED IN RAM)",
            &mut b_line,
        ),
        if (snap.ufs_utrl_flags_mask & DMA_FLAG_IN_RSV) != 0 { pal.warn } else { pal.text0 },
        2,
    );

    draw_mono_string(surf, 56, 1034, "U_PREV :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1034,
        format_rsv_line(
            snap.ufs_utrl_prev_base,
            snap.ufs_utrl_prev_size,
            None,
            &snap.ufs_utrl_prev_label,
            snap.ufs_utrl_prev_label_len,
            "NONE",
            &mut b_line,
        ),
        pal.text1,
        2,
    );

    draw_mono_string(surf, 56, 1070, "U_NEXT :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1070,
        format_rsv_line(
            snap.ufs_utrl_next_base,
            snap.ufs_utrl_next_size,
            None,
            &snap.ufs_utrl_next_label,
            snap.ufs_utrl_next_label_len,
            "NONE",
            &mut b_line,
        ),
        pal.text1,
        2,
    );

    draw_mono_string(surf, 56, 1108, "UTMRL64:", pal.text1, 2);
    draw_mono_string(surf, 212, 1108, format_hex64_buf(utmrl_64, &mut b64), pal.text0, 2);
    draw_mono_string(surf, 592, 1108, snap.ufs_utmrl_class_label, pal.warn, 2);

    draw_mono_string(surf, 56, 1144, "T_FLAGS:", pal.text1, 2);
    draw_mono_string(surf, 212, 1144, format_dma_flags_line(snap.ufs_utmrl_flags_mask, &mut b_line), pal.text0, 2);

    draw_mono_string(surf, 56, 1180, "T_BANK :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1180,
        format_bank_row(None, snap.ufs_utmrl_ram_base, snap.ufs_utmrl_ram_size, &mut b_bank),
        pal.text0,
        2,
    );

    draw_mono_string(surf, 56, 1216, "T_RSV  :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1216,
        format_rsv_line(
            snap.ufs_utmrl_rsv_base,
            snap.ufs_utmrl_rsv_size,
            if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RSV) != 0 {
                Some(snap.ufs_utmrl_flags_mask)
            } else {
                None
            },
            &snap.ufs_utmrl_rsv_label,
            snap.ufs_utmrl_rsv_label_len,
            if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RAM) != 0 {
                "NONE (UNRESERVED IN RAM)"
            } else {
                "NONE"
            },
            &mut b_line,
        ),
        if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RSV) != 0 { pal.warn } else { pal.text0 },
        2,
    );

    draw_mono_string(surf, 56, 1254, "KMAP   :", pal.text1, 2);
    draw_mono_string(surf, 212, 1254, "0x80000000..0x88000000 (128M TTBR1)", pal.text0, 2);

    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_hex_compact(snap.ufs_alloc_base);
        f.push_str("..");
        f.push_hex_compact(snap.ufs_alloc_base.saturating_add(snap.ufs_alloc_size));
        f.push_str(" C:");
        f.push_hex_compact(snap.ufs_safe_ceiling);
        draw_mono_string(surf, 56, 1290, "ALLOC  :", pal.text1, 2);
        draw_mono_string(surf, 212, 1290, f.finish(), pal.text0, 2);
    }

    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_hex_compact(snap.ufs_dtb_addr);
        f.push_str("+");
        f.push_hex_compact(snap.ufs_dtb_size);
        f.push_str(if snap.ufs_dtbo_merged { " DTBO:YES" } else { " DTBO:NO" });
        draw_mono_string(surf, 56, 1326, "DTB    :", pal.text1, 2);
        draw_mono_string(surf, 212, 1326, f.finish(), pal.text0, 2);
    }

    // Card C (`y = 1386..1850`, h=464): Runtime `/memory` banks `[0..10)`
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1386, CONTENT_W, 464, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 1402, "Runtime /memory Banks (0..9)", pal.accent, pal.base1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_str("BK:");
        f.push_u64(snap.ufs_ram_bank_count as u64);
        f.push_str(" RSV:");
        f.push_u64(snap.ufs_reserved_count as u64);
        f.push_str(" MR:");
        f.push_u64(snap.ufs_memreserve_count as u64);
        let cnt_str = f.finish();
        let cnt_w = crate::ui::font::measure_str_px(cnt_str, 2) + 32;
        draw_pill_badge(
            surf,
            (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(cnt_w),
            1396,
            34,
            cnt_str,
            pal.surface_alt,
            pal.text0,
            2,
        );
    }
    let bank_total = (snap.ufs_ram_bank_count as usize).min(16);
    for row in 0..bank_total.min(10) {
        let (b, s) = snap.ufs_ram_banks[row];
        draw_mono_string(
            surf,
            56,
            1444 + row * 38,
            format_bank_row(Some(row), b, s, &mut b_bank),
            pal.text0,
            2,
        );
    }
    if bank_total == 0 {
        draw_mono_string(surf, 56, 1444, "NO RUNTIME DTB /memory BANKS CAPTURED", pal.warn, 2);
    }

    // Card D (`y = 1864..2238`, h=374): Remaining `/memory` banks, Partition Scope & Retention Summary
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1864, CONTENT_W, 374, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 1882, "Partition Protection, Policy & Banks 10..14", pal.accent, pal.base1, 2);
    let ro_tag = if snap.ufs_rw_persistent {
        "RW SCOPED GPT"
    } else if snap.ufs_ro_guard {
        "0 WRITES (RO)"
    } else {
        "GUARD FAULT"
    };
    let ro_w = crate::ui::font::measure_str_px(ro_tag, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(ro_w),
        1876,
        34,
        ro_tag,
        pal.surface_alt,
        if snap.ufs_rw_persistent {
            pal.ok
        } else if snap.ufs_ro_guard {
            pal.warn
        } else {
            pal.alert
        },
        2,
    );
    let rem_rows = bank_total.saturating_sub(10).min(4);
    for r in 0..rem_rows {
        let bi = 10 + r;
        let (b, s) = snap.ufs_ram_banks[bi];
        draw_mono_string(
            surf,
            56,
            1926 + r * 36,
            format_bank_row(Some(bi), b, s, &mut b_bank),
            pal.text0,
            2,
        );
    }
    let policy_y = 1926 + rem_rows * 36;
    draw_mono_string(
        surf,
        56,
        policy_y,
        if snap.ufs_rw_persistent {
            "ALLOW: indos_persist/kpan/last_parti*"
        } else {
            "ALLOW SCP: NONE (RO FLASH GUARD LOCKED)"
        },
        if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(
        surf,
        56,
        policy_y + 38,
        "DENY : *_b SlotB, xbl/abl, modemst, persist, meta",
        pal.alert,
        2,
    );
    let mut b_p = [0u8; 48];
    let mut pf = FixedDiagBuf::new(&mut b_p);
    pf.push_str("POSTURE: ");
    pf.push_str(ui.settings.persistence_posture().short_label());
    pf.push_str(" | OWNER: ");
    pf.push_str(snap.ufs_ownership_label);
    draw_mono_string(surf, 56, policy_y + 76, pf.finish(), pal.text0, 2);
}

fn render_display_test<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(surf, ui.screen.title(ui.locale()), Some("Tap pattern or use buttons below"), ui, pal);

    let t_vp = targets[4];
    let cx = t_vp.x as usize;
    let cy = t_vp.y as usize;
    let cw = t_vp.w as usize;
    let ch = t_vp.h as usize;

    draw_elevated_card(surf, cx, cy, cw, ch, RADIUS_L, pal.base1, false, false, pal);
    let ix = cx + 16;
    let iy = cy + 16;
    let iw = cw - 32;
    let ih = ch - 32;

    match ui.display_pattern % 4 {
        0 => {
            let bars = [
                0xFFFF_3B30, 0xFFFF_9500, 0xFFFF_CC00, 0xFF34_C759,
                0xFF00_C7BE, 0xFF00_7AFF, pal.accent, 0xFFFF_FFFF,
            ];
            let bw = iw / bars.len();
            for (i, &c) in bars.iter().enumerate() {
                surf.fill_rect(ix + i * bw, iy, bw, ih, c);
            }
        }
        1 => {
            let bands = 16usize;
            let bh = ih / bands;
            for b in 0..bands {
                let v = ((b * 255) / (bands - 1)) as u32;
                surf.fill_rect(ix, iy + b * bh, iw, bh, 0xFF00_0000 | (v << 16) | (v << 8) | v);
            }
        }
        2 => {
            let cell = 84usize;
            for row in 0..(ih / cell) {
                for col in 0..(iw / cell) {
                    let c = if (row + col) % 2 == 0 { pal.text0 } else { pal.base0 };
                    surf.fill_rect(ix + col * cell, iy + row * cell, cell, cell, c);
                }
            }
        }
        _ => {
            surf.fill_rect(ix, iy, iw, ih, pal.surface_alt);
            surf.fill_rect(ix + iw / 2 - 2, iy, 4, ih, pal.accent);
            surf.fill_rect(ix, iy + ih / 2 - 2, iw, 4, pal.saffron);
            draw_rounded_ring(surf, ix + 60, iy + 60, iw - 120, ih - 120, 32, 4, pal.ok);
        }
    }

    let pat_lbl = match ui.display_pattern % 4 {
        0 => "Color Bars",
        1 => "Grayscale Ramp",
        2 => "Contrast Checkerboard",
        _ => "Alignment Grid",
    };
    draw_pill_badge(surf, ix + 24, iy + 24, 52, pat_lbl, pal.base1, pal.text0, 2);

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    for idx in [5usize, 6usize] {
        let t = targets[idx];
        draw_pill_button(
            surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label,
            if idx == 6 { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx), k_focus == Some(idx), sc, pal,
        );
    }
}

fn render_touch_test<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(surf, ui.screen.title(ui.locale()), Some("Draw continuously across canvas"), ui, pal);

    let mut bx = [0u8; 20];
    let mut by = [0u8; 20];
    let mut bs = [0u8; 20];

    // Minimalist stone status pill (`y = 248..318`)
    fill_rounded_rect(surf, SCREEN_MARGIN_X, 248, CONTENT_W, 70, 35, pal.surface_alt);
    draw_string_aa(surf, 68, 266, "X:", pal.text1, pal.surface_alt, 2);
    draw_mono_string(surf, 108, 266, format_u64_buf(ui.pointer_x as u64, &mut bx), pal.text0, 2);
    draw_string_aa(surf, 238, 266, "Y:", pal.text1, pal.surface_alt, 2);
    draw_mono_string(surf, 278, 266, format_u64_buf(ui.pointer_y as u64, &mut by), pal.text0, 2);
    draw_string_aa(surf, 430, 266, "Strokes:", pal.text1, pal.surface_alt, 2);
    draw_mono_string(surf, 560, 266, format_u64_buf(ui.stroke_count as u64, &mut bs), pal.accent, 2);
    draw_string_aa(surf, 720, 266, ui.status_banner, pal.ok, pal.surface_alt, 2);

    // Expansive soft studio canvas (`targets[4]`)
    let c_tgt = targets[4];
    let cx = c_tgt.x as usize;
    let cy = c_tgt.y as usize;
    let cw = c_tgt.w as usize;
    let ch = c_tgt.h as usize;
    draw_elevated_card(surf, cx, cy, cw, ch, RADIUS_L, pal.base1, false, false, pal);

    // Delicate calibration reference dots instead of harsh full lines
    for gy in (cy + 160..cy + ch - 40).step_by(160) {
        for gx in (cx + 160..cx + cw - 40).step_by(160) {
            fill_rounded_rect(surf, gx - 2, gy - 2, 5, 5, 2, pal.border_subtle);
        }
    }

    if ui.trace_count == 0 {
        draw_string_centered_aa(surf, cx, cy, cw, ch, "Touch and drag anywhere inside canvas", pal.text1, pal.base1, 2);
    } else {
        for i in 0..ui.trace_count {
            let p = ui.trace_pts[i];
            let dot_col = if p.is_real_finger { pal.ok } else { pal.accent };
            let px = (p.x as usize).clamp(cx + 8, cx + cw - 8);
            let py = (p.y as usize).clamp(cy + 8, cy + ch - 8);
            if p.connected && i + 1 < ui.trace_count {
                let prev = ui.trace_pts[i + 1];
                let qx = (prev.x as usize).clamp(cx + 8, cx + cw - 8);
                let qy = (prev.y as usize).clamp(cy + 8, cy + ch - 8);
                draw_line_segment(surf, qx, qy, px, py, 9, dot_col);
            } else {
                fill_rounded_rect(surf, px - 6, py - 6, 12, 12, 6, dot_col);
            }
        }
    }

    let clr = targets[5];
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    draw_pill_button(
        surf, clr.x as usize, clr.y as usize, clr.w as usize, clr.h as usize, 52, clr.label,
        ButtonRole::Secondary, cap == Some(5), k_focus == Some(5), ui.text_scale().body_scale(), pal,
    );
}

fn format_hms_u32(total_sec: u32, buf: &mut [u8; 10]) -> &str {
    let h = total_sec / 3600;
    let m = (total_sec / 60) % 60;
    let s = total_sec % 60;
    let mut pos = 0usize;
    if h > 0 {
        let hh = h.min(99) as u8;
        buf[pos] = b'0' + (hh / 10);
        buf[pos + 1] = b'0' + (hh % 10);
        buf[pos + 2] = b':';
        pos += 3;
    }
    buf[pos] = b'0' + ((m as u8) / 10);
    buf[pos + 1] = b'0' + ((m as u8) % 10);
    buf[pos + 2] = b':';
    buf[pos + 3] = b'0' + ((s as u8) / 10);
    buf[pos + 4] = b'0' + ((s as u8) % 10);
    pos += 5;
    core::str::from_utf8(&buf[..pos]).unwrap_or("00:00")
}

fn render_clock_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        "Clock",
        Some("System wall clock, stopwatch & countdown timer"),
        ui,
        pal,
    );

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    // Top mode tabs (`targets[4..=6]`)
    for idx in 4usize..=6 {
        let t = targets[idx];
        let active = match (idx, ui.clock_app.tab) {
            (4, ClockTab::Clock) | (5, ClockTab::Stopwatch) | (6, ClockTab::Timer) => true,
            _ => false,
        };
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            38,
            t.label,
            if active { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }

    match ui.clock_app.tab {
        ClockTab::Clock => {
            draw_elevated_card(surf, 48, 332, CONTENT_W, 372, RADIUS_L, pal.base1, false, false, pal);
            let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
            let tz = ui.settings.timezone();
            let is_24h = ui.settings.clock_24h();
            let src_bg = if wall_src.is_valid_wall_clock() { pal.saffron_soft } else { pal.surface_alt };
            let src_fg = if wall_src.is_valid_wall_clock() { pal.saffron } else { pal.warn };
            draw_pill_badge(surf, 76, 356, 40, wall_src.label(), src_bg, src_fg, 2);

            if wall_src.is_valid_wall_clock() {
                let dt = DateTime::from_unix_sec(wall_epoch, tz.offset_sec());
                let mut hms_buf = [0u8; 16];
                let hms = format_time_hhmmss(dt, is_24h, &mut hms_buf);
                let hero_digits = if hms.len() >= 8 { &hms[..8] } else { hms };
                draw_hero_clock(surf, HANOIP_WIDTH / 2, 424, hero_digits, pal.text0, pal.saffron);
                if !is_24h {
                    let ampm = if dt.hour < 12 { "AM" } else { "PM" };
                    draw_pill_badge(surf, 920, 444, 44, ampm, pal.accent_soft, pal.accent, 2);
                }
                let mut wd_buf = [0u8; 24];
                let wd_str = format_weekday_date(dt, &mut wd_buf);
                draw_string_centered_aa(surf, 80, 580, 920, 40, wd_str, pal.text0, pal.base1, sc);
                draw_string_centered_aa(surf, 80, 628, 920, 40, tz.region(), pal.text1, pal.base1, 2);
            } else {
                draw_hero_clock(surf, HANOIP_WIDTH / 2, 424, "--:--:--", pal.text1, pal.warn);
                draw_string_centered_aa(
                    surf,
                    80,
                    588,
                    920,
                    40,
                    "Hardware RTC unavailable - tap +/- below to set manually",
                    pal.warn,
                    pal.base1,
                    2,
                );
            }

            if let Some((idx, t)) = find_target_by_action(targets, UiAction::CycleTimezone) {
                render_grouped_row(surf, t, tz.label(), cap == Some(idx), k_focus == Some(idx), true, sc, pal);
            }
            let fmt_val = if is_24h { "24-Hour" } else { "12-Hour" };
            if let Some((idx, t)) = find_target_by_action(targets, UiAction::ToggleClock24h) {
                render_grouped_row(surf, t, fmt_val, cap == Some(idx), k_focus == Some(idx), false, sc, pal);
            }

            for idx in 9usize..targets.len() {
                let t = targets[idx];
                let role = if matches!(t.action, UiAction::SyncHardwareRtc) {
                    ButtonRole::Primary
                } else {
                    ButtonRole::Secondary
                };
                draw_pill_button(
                    surf,
                    t.x as usize,
                    t.y as usize,
                    t.w as usize,
                    t.h as usize,
                    32,
                    t.label,
                    role,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            // Hardware Provenance Card (`y = 1276..1580`)
            draw_elevated_card(surf, 48, 1276, CONTENT_W, 300, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, 76, 1308, "Hardware Time Source & Policy", pal.text0, pal.surface_alt, sc);
            let mut fq_buf = [0u8; 20];
            draw_mono_string(surf, 76, 1364, "SOURCE:", pal.text1, 2);
            draw_mono_string(surf, 240, 1364, wall_src.label(), pal.accent, 2);
            draw_mono_string(surf, 76, 1412, "CNTFRQ:", pal.text1, 2);
            draw_mono_string(surf, 240, 1412, format_u64_buf(snap.cntfrq_hz, &mut fq_buf), pal.text0, 2);
            draw_mono_string(surf, 520, 1412, "HZ", pal.text1, 2);
            draw_mono_string(surf, 76, 1460, "HANOIP:", pal.text1, 2);
            draw_mono_string(surf, 240, 1460, snap.pm6150_rtc_status, pal.warn, 2);
            draw_string_aa(
                surf,
                76,
                1514,
                "Monotonic CNTPCT_EL0 ticks continuously with zero synthetic RTC",
                pal.text1,
                pal.surface_alt,
                2,
            );
        }
        ClockTab::Stopwatch => {
            draw_elevated_card(surf, 48, 332, CONTENT_W, 448, RADIUS_L, pal.base1, false, false, pal);
            let elapsed_ms = ui.clock_app.stopwatch.elapsed_ms(snap.monotonic_ms);
            let state_lbl = if ui.clock_app.stopwatch.running {
                "Running (CNTPCT_EL0)"
            } else if elapsed_ms > 0 {
                "Paused"
            } else {
                "Ready"
            };
            draw_pill_badge(
                surf,
                76,
                356,
                40,
                state_lbl,
                if ui.clock_app.stopwatch.running { pal.accent_soft } else { pal.surface_alt },
                if ui.clock_app.stopwatch.running { pal.ok } else { pal.text1 },
                2,
            );

            let mut sw_buf = [0u8; 16];
            let sw_str = format_stopwatch_ms(elapsed_ms, &mut sw_buf);
            let hero_mmss = if sw_str.len() >= 5 { &sw_str[..5] } else { "00:00" };
            draw_hero_clock(surf, HANOIP_WIDTH / 2, 424, hero_mmss, pal.text0, pal.saffron);
            draw_string_centered_aa(surf, 120, 594, 840, 64, sw_str, pal.accent, pal.base1, 4);

            for idx in 7usize..=9 {
                if idx < targets.len() {
                    let t = targets[idx];
                    let role = if idx == 7 { ButtonRole::Primary } else { ButtonRole::Secondary };
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 40, t.label,
                        role, cap == Some(idx), k_focus == Some(idx), sc, pal,
                    );
                }
            }

            draw_elevated_card(surf, 48, 972, CONTENT_W, 420, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, 76, 1004, "Recorded Laps (Most Recent First)", pal.text0, pal.surface_alt, sc);
            if ui.clock_app.stopwatch.lap_count == 0 {
                draw_string_aa(surf, 76, 1076, "No laps recorded yet - tap Lap while running", pal.text1, pal.surface_alt, 2);
            } else {
                for li in 0..(ui.clock_app.stopwatch.lap_count as usize).min(4) {
                    let ly = 1072 + li * 72;
                    let mut lb = [b'L', b'a', b'p', b' ', b'1', b':'];
                    lb[4] = b'1' + (li as u8);
                    let lap_lbl = core::str::from_utf8(&lb).unwrap_or("Lap:");
                    let mut lms_b = [0u8; 16];
                    let lms_s = format_stopwatch_ms(ui.clock_app.stopwatch.laps_ms[li], &mut lms_b);
                    draw_mono_string(surf, 76, ly, lap_lbl, pal.text1, 3);
                    draw_mono_string(surf, 260, ly, lms_s, pal.text0, 3);
                }
            }
        }
        ClockTab::Timer => {
            draw_elevated_card(surf, 48, 332, CONTENT_W, 408, RADIUS_L, pal.base1, false, false, pal);
            let rem_ms = ui.clock_app.timer.remaining_ms(snap.monotonic_ms);
            let rem_sec = if ui.clock_app.timer.running && rem_ms > 0 {
                ((rem_ms + 999) / 1000) as u32
            } else {
                (rem_ms / 1000) as u32
            };
            let badge_s = if ui.clock_app.timer.expired {
                "EXPIRED - Timer Reached 00:00"
            } else if ui.clock_app.timer.running {
                "Counting Down"
            } else {
                "Ready"
            };
            draw_pill_badge(
                surf,
                76,
                356,
                40,
                badge_s,
                if ui.clock_app.timer.expired { pal.alert } else { pal.saffron_soft },
                if ui.clock_app.timer.expired { pal.on_accent } else { pal.saffron },
                2,
            );
            let mut rem_b = [0u8; 10];
            let rem_s = format_hms_u32(rem_sec, &mut rem_b);
            draw_hero_clock(surf, HANOIP_WIDTH / 2, 424, rem_s, pal.text0, pal.saffron);

            let mut pre_b = [0u8; 10];
            let pre_s = format_hms_u32(ui.clock_app.timer.configured_sec, &mut pre_b);
            draw_string_aa(surf, 360, 614, "Configured:", pal.text1, pal.base1, 2);
            draw_mono_string(surf, 560, 614, pre_s, pal.accent, 2);

            for idx in 7usize..targets.len() {
                let t = targets[idx];
                let role = if matches!(t.action, UiAction::ClockTimerToggle) {
                    ButtonRole::Primary
                } else {
                    ButtonRole::Secondary
                };
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 36, t.label,
                    role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }

            draw_elevated_card(surf, 48, 1068, CONTENT_W, 200, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, 76, 1104, "Countdown Engine", pal.text0, pal.surface_alt, sc);
            draw_string_aa(
                surf,
                76,
                1162,
                if ui.clock_app.timer.expired {
                    "Notification posted to system shade - tap Dismiss or Reset"
                } else {
                    "Driven by ARM64 CNTPCT_EL0 monotonic counter (sleep-free)"
                },
                if ui.clock_app.timer.expired { pal.alert } else { pal.text1 },
                pal.surface_alt,
                2,
            );
        }
    }

    draw_string_centered_aa(surf, 100, 1620, 880, 44, ui.status_banner, pal.text1, pal.base0, 2);
}

fn draw_right_aligned_str<S: PixelSurface + ?Sized>(
    surf: &mut S,
    right_x: usize,
    y: usize,
    max_w: usize,
    s: &str,
    fg: u32,
    bg: u32,
    pref_scale: usize,
) {
    let mut sc = pref_scale;
    while sc > 1 && measure_str_px(s, sc) > max_w {
        sc -= 1;
    }
    let w = measure_str_px(s, sc);
    let draw_x = right_x.saturating_sub(w);
    draw_string_aa(surf, draw_x, y, s, fg, bg, sc);
}

fn calc_key_role(key: CalcKey) -> ButtonRole {
    match key {
        CalcKey::Equals => ButtonRole::Primary,
        CalcKey::ClearAll => ButtonRole::Destructive,
        CalcKey::Digit(_) | CalcKey::Dot => ButtonRole::Secondary,
        _ => ButtonRole::Chip,
    }
}

fn render_calculator_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        ui.screen.title(ui.locale()),
        Some("Arithmetic, scientific & rolling history"),
        ui,
        pal,
    );

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    // Top mode tabs (`targets[4..=6]`)
    for idx in 4usize..=6 {
        let t = targets[idx];
        let active = matches!(
            (idx, ui.calculator.tab),
            (4, CalcTab::Standard) | (5, CalcTab::Scientific) | (6, CalcTab::History)
        );
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            38,
            t.label,
            if active { ButtonRole::Primary } else { ButtonRole::Secondary },
            cap == Some(idx),
            k_focus == Some(idx),
            sc,
            pal,
        );
    }

    match ui.calculator.tab {
        CalcTab::Standard => {
            draw_elevated_card(surf, 48, 328, CONTENT_W, 268, RADIUS_L, pal.base1, false, false, pal);
            draw_pill_badge(
                surf,
                76,
                348,
                40,
                if ui.calculator.deg_mode { "Standard - DEG" } else { "Standard - RAD" },
                pal.saffron_soft,
                pal.saffron,
                2,
            );
            let mut hb = [0u8; 40];
            let h_lbl = format_count_label("History: ", ui.calculator.history_count as usize, "/20", &mut hb);
            draw_pill_badge(surf, 760, 348, 40, h_lbl, pal.surface_alt, pal.text1, 2);

            draw_right_aligned_str(
                surf,
                996,
                412,
                910,
                ui.calculator.expr_str(),
                if ui.calculator.just_evaluated { pal.text1 } else { pal.text0 },
                pal.base1,
                4,
            );
            if let Some(err) = ui.calculator.error {
                draw_right_aligned_str(surf, 996, 502, 910, err.label(), pal.alert, pal.base1, 3);
            } else {
                draw_right_aligned_str(
                    surf,
                    996,
                    496,
                    910,
                    ui.calculator.preview_str(),
                    if ui.calculator.just_evaluated { pal.accent } else { pal.text1 },
                    pal.base1,
                    5,
                );
            }

            for idx in 7usize..targets.len() {
                let t = targets[idx];
                let role = match t.action {
                    UiAction::CalcPress(k) => calc_key_role(k),
                    _ => ButtonRole::Secondary,
                };
                draw_pill_button(
                    surf,
                    t.x as usize,
                    t.y as usize,
                    t.w as usize,
                    t.h as usize,
                    32,
                    t.label,
                    role,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    4,
                    pal,
                );
            }

            draw_elevated_card(surf, 48, 1488, CONTENT_W, 112, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(
                surf,
                76,
                1514,
                "Precedence: ^ > * / > + - | Implicit mul supported e.g. 2(3+4)",
                pal.text1,
                pal.surface_alt,
                2,
            );
            draw_string_aa(
                surf,
                76,
                1552,
                "Switch to Scientific for trig, logs, roots & constants",
                pal.accent,
                pal.surface_alt,
                2,
            );
        }
        CalcTab::Scientific => {
            draw_elevated_card(surf, 48, 328, CONTENT_W, 244, RADIUS_L, pal.base1, false, false, pal);
            draw_pill_badge(surf, 76, 356, 40, "Scientific Mode", pal.saffron_soft, pal.saffron, 2);

            if targets.len() > 7 {
                let deg_btn = targets[7];
                draw_pill_button(
                    surf,
                    deg_btn.x as usize,
                    deg_btn.y as usize,
                    deg_btn.w as usize,
                    deg_btn.h as usize,
                    36,
                    deg_btn.label,
                    ButtonRole::Chip,
                    cap == Some(7),
                    k_focus == Some(7),
                    sc,
                    pal,
                );
            }

            draw_right_aligned_str(
                surf,
                996,
                428,
                910,
                ui.calculator.expr_str(),
                if ui.calculator.just_evaluated { pal.text1 } else { pal.text0 },
                pal.base1,
                3,
            );
            if let Some(err) = ui.calculator.error {
                draw_right_aligned_str(surf, 996, 496, 910, err.label(), pal.alert, pal.base1, 3);
            } else {
                draw_right_aligned_str(
                    surf,
                    996,
                    492,
                    910,
                    ui.calculator.preview_str(),
                    if ui.calculator.just_evaluated { pal.accent } else { pal.text1 },
                    pal.base1,
                    4,
                );
            }

            for idx in 8usize..targets.len() {
                let t = targets[idx];
                let role = match t.action {
                    UiAction::CalcPress(k) => calc_key_role(k),
                    _ => ButtonRole::Secondary,
                };
                let label_sc = if t.label.len() >= 3 { 2 } else { 3 };
                draw_pill_button(
                    surf,
                    t.x as usize,
                    t.y as usize,
                    t.w as usize,
                    t.h as usize,
                    28,
                    t.label,
                    role,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    label_sc,
                    pal,
                );
            }

            draw_elevated_card(surf, 48, 1446, CONTENT_W, 128, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(
                surf,
                76,
                1474,
                if ui.calculator.deg_mode {
                    "Angle unit: Degrees (sin(30) = 0.5, tan(45) = 1)"
                } else {
                    "Angle unit: Radians (sin(pi/2) = 1)"
                },
                pal.text0,
                pal.surface_alt,
                2,
            );
            draw_string_aa(
                surf,
                76,
                1520,
                "All calculations run locally with IEEE-754 f64 (0 heap)",
                pal.text1,
                pal.surface_alt,
                2,
            );
        }
        CalcTab::History => {
            draw_string_aa(surf, 48, 350, "Rolling Session History (tap to recall)", pal.text0, pal.base0, sc);
            if targets.len() > 7 {
                let clr = targets[7];
                draw_pill_button(
                    surf,
                    clr.x as usize,
                    clr.y as usize,
                    clr.w as usize,
                    clr.h as usize,
                    36,
                    clr.label,
                    ButtonRole::Destructive,
                    cap == Some(7),
                    k_focus == Some(7),
                    2,
                    pal,
                );
            }
            if ui.calculator.history_count == 0 {
                draw_elevated_card(surf, 48, 444, CONTENT_W, 200, RADIUS_L, pal.base1, false, false, pal);
                draw_string_aa(surf, 76, 486, "No saved calculations yet", pal.text0, pal.base1, sc);
                draw_string_aa(
                    surf,
                    76,
                    544,
                    "Evaluate any expression with = to save up to 20 items",
                    pal.text1,
                    pal.base1,
                    2,
                );
            } else {
                for idx in 8usize..targets.len() {
                    let t = targets[idx];
                    let entry_idx = idx - 8;
                    if entry_idx >= ui.calculator.history_count as usize {
                        break;
                    }
                    let item = ui.calculator.history[entry_idx];
                    let pressed = cap == Some(idx);
                    let focused = k_focus == Some(idx);
                    draw_elevated_card(
                        surf,
                        t.x as usize,
                        t.y as usize,
                        t.w as usize,
                        t.h as usize,
                        RADIUS_L,
                        pal.base1,
                        pressed,
                        focused,
                        pal,
                    );
                    let bg = if pressed { pal.accent_soft } else { pal.base1 };
                    draw_string_aa(surf, t.x as usize + 28, t.y as usize + 32, item.expr_str(), pal.text0, bg, 3);
                    draw_right_aligned_str(
                        surf,
                        t.x as usize + t.w as usize - 28,
                        t.y as usize + 30,
                        420,
                        item.result_str(),
                        pal.accent,
                        bg,
                        3,
                    );
                }
            }
        }
    }

    draw_string_centered_aa(surf, 100, 1624, 880, 44, ui.status_banner, pal.text1, pal.base0, 2);
}

fn push_ascii_slice(buf: &mut [u8], pos: &mut usize, s: &str) {
    for &b in s.as_bytes() {
        if *pos < buf.len() {
            buf[*pos] = b;
            *pos += 1;
        }
    }
}

fn format_day_num<'a>(d: u8, buf: &'a mut [u8; 4]) -> &'a str {
    let mut pos = 0usize;
    if d >= 10 {
        buf[pos] = b'0' + (d / 10);
        pos += 1;
    }
    buf[pos] = b'0' + (d % 10);
    pos += 1;
    core::str::from_utf8(&buf[..pos]).unwrap_or("1")
}

fn format_month_year<'a>(d: CivilDate, buf: &'a mut [u8; 24]) -> &'a str {
    let mut pos = 0usize;
    push_ascii_slice(buf, &mut pos, d.month_name());
    push_ascii_slice(buf, &mut pos, " ");
    let mut yb = [0u8; 20];
    let ys = format_u64_buf(d.year.max(0) as u64, &mut yb);
    push_ascii_slice(buf, &mut pos, ys);
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

fn format_date_and_hm<'a>(utc_sec: i64, tz_off: i32, buf: &'a mut [u8; 32]) -> &'a str {
    let d = CivilDate::from_utc_epoch(utc_sec, tz_off);
    let mut db = [0u8; 24];
    let mut hb = [0u8; 8];
    let mut pos = 0usize;
    push_ascii_slice(buf, &mut pos, format_civil_date(d, &mut db));
    push_ascii_slice(buf, &mut pos, "  ");
    push_ascii_slice(buf, &mut pos, format_local_hm(utc_sec, tz_off, &mut hb));
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

fn format_event_time_span<'a>(ev: &CalendarEvent, tz_off: i32, show_date: bool, buf: &'a mut [u8; 48]) -> &'a str {
    let mut pos = 0usize;
    let mut b1 = [0u8; 8];
    let mut b2 = [0u8; 8];
    if show_date {
        let sd = CivilDate::from_utc_epoch(ev.start_utc_sec, tz_off);
        let mut db = [0u8; 24];
        push_ascii_slice(buf, &mut pos, format_civil_date(sd, &mut db));
        push_ascii_slice(buf, &mut pos, "  ");
    }
    push_ascii_slice(buf, &mut pos, format_local_hm(ev.start_utc_sec, tz_off, &mut b1));
    push_ascii_slice(buf, &mut pos, " - ");
    push_ascii_slice(buf, &mut pos, format_local_hm(ev.end_utc_sec, tz_off, &mut b2));
    if ev.crosses_midnight(tz_off) {
        push_ascii_slice(buf, &mut pos, " (+1d)");
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("")
}

fn render_cal_event_card<S: PixelSurface + ?Sized>(
    surf: &mut S,
    t: UiTarget,
    ev: &CalendarEvent,
    tz_off: i32,
    show_date: bool,
    pressed: bool,
    focused: bool,
    sc: usize,
    pal: &ThemePalette,
) {
    let bg = if pressed { pal.accent_soft } else { pal.base1 };
    draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, pressed, focused, pal);
    // Accent bar on left edge of event card
    let bar_col = if ev.crosses_midnight(tz_off) { pal.saffron } else { pal.accent };
    fill_rounded_rect(surf, t.x as usize + 12, t.y as usize + 18, 8, t.h as usize - 36, 4, bar_col);

    let mut span_b = [0u8; 48];
    let span_s = format_event_time_span(ev, tz_off, show_date, &mut span_b);
    draw_string_aa(surf, t.x as usize + 36, t.y as usize + 18, ev.title_str(), pal.text0, bg, sc);
    draw_string_aa(surf, t.x as usize + 36, t.y as usize + 66, span_s, pal.text1, bg, 2);

    if ev.location_len > 0 {
        draw_right_aligned_str(
            surf,
            t.x as usize + t.w as usize - 54,
            t.y as usize + 22,
            320,
            ev.location_str(),
            pal.accent,
            bg,
            2,
        );
    }
    if let Some(_) = ev.reminder_mins {
        let r_txt = if ev.reminder_fired { "Notified" } else { CalendarEvent::reminder_label(ev.reminder_mins) };
        draw_right_aligned_str(
            surf,
            t.x as usize + t.w as usize - 54,
            t.y as usize + 66,
            260,
            r_txt,
            if ev.reminder_fired { pal.ok } else { pal.saffron },
            bg,
            2,
        );
    }
    draw_icon(surf, t.x as usize + t.w as usize - 40, t.y as usize + (t.h as usize / 2).saturating_sub(12), 24, IconKind::ChevronRight, pal.text1);
}

fn render_calendar_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let tz = ui.settings.timezone();
    let tz_off = tz.offset_sec();
    let today_opt = if ui.today_valid {
        Some(CivilDate::from_utc_epoch(ui.today_utc_sec, tz_off))
    } else {
        None
    };
    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    let subtitle = if ui.today_valid {
        ui.settings.persistence_posture().detail_label()
    } else {
        "Wall clock unset - set Clock to anchor Today & reminders"
    };
    render_screen_title(surf, ui.screen.title(ui.locale()), Some(subtitle), ui, pal);

    match ui.calendar.view {
        CalView::Month | CalView::Week | CalView::Day | CalView::Agenda => {
            // Top View Switcher Tabs (`targets[4..=7]`)
            for idx in 4usize..=7 {
                let t = targets[idx];
                let active = match (idx, ui.calendar.view) {
                    (4, CalView::Month)
                    | (5, CalView::Week)
                    | (6, CalView::Day)
                    | (7, CalView::Agenda) => true,
                    _ => false,
                };
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 36, t.label,
                    if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }

            // Header Action Buttons
            for (idx, &t) in targets.iter().enumerate() {
                if matches!(
                    t.action,
                    UiAction::CalStepPeriod(_) | UiAction::CalGoToday | UiAction::CalNewEvent
                ) {
                    let role = if matches!(t.action, UiAction::CalNewEvent) {
                        ButtonRole::Primary
                    } else {
                        ButtonRole::Secondary
                    };
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 36, t.label,
                        role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            let sel = ui.calendar.selected_date;
            match ui.calendar.view {
                CalView::Month => {
                    let mut my_b = [0u8; 24];
                    let my_s = format_month_year(sel, &mut my_b);
                    draw_string_centered_aa(surf, 176, 326, 364, 48, my_s, pal.text0, pal.base0, sc);

                    let wd_names = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
                    for (col, &wn) in wd_names.iter().enumerate() {
                        draw_string_centered_aa(surf, 48 + col * 142, 412, 132, 32, wn, pal.text1, pal.base0, 2);
                    }

                    for (idx, &t) in targets.iter().enumerate() {
                        if let UiAction::CalSelectDate(d) = t.action {
                            let is_sel = d == sel;
                            let is_today = today_opt == Some(d);
                            let has_ev = ui.calendar.has_events_on_date(d, tz_off);
                            let bg = if is_sel {
                                pal.accent
                            } else if is_today {
                                pal.saffron_soft
                            } else if cap == Some(idx) {
                                pal.accent_soft
                            } else {
                                pal.base1
                            };
                            let fg = if is_sel {
                                pal.on_accent
                            } else if is_today {
                                pal.saffron
                            } else {
                                pal.text0
                            };
                            fill_rounded_rect(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, bg);
                            if is_today && !is_sel {
                                draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 2, pal.saffron);
                            } else if k_focus == Some(idx) {
                                draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 3, pal.border_focus);
                            }
                            let mut db = [0u8; 4];
                            let d_s = format_day_num(d.day, &mut db);
                            draw_string_centered_aa(surf, t.x as usize, t.y as usize + 16, t.w as usize, 40, d_s, fg, bg, sc);
                            if has_ev {
                                let dot_c = if is_sel { pal.saffron } else { pal.accent };
                                fill_rounded_rect(surf, t.x as usize + (t.w as usize / 2) - 10, t.y as usize + 66, 20, 8, 4, dot_c);
                            }
                        }
                    }

                    let mut sd_b = [0u8; 24];
                    let sd_s = format_civil_date(sel, &mut sd_b);
                    draw_string_aa(surf, 48, 1080, sd_s, pal.text0, pal.base0, sc);
                    if today_opt == Some(sel) {
                        draw_pill_badge(surf, 440, 1076, 36, "Today", pal.saffron_soft, pal.saffron, 2);
                    }

                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    let cnt = ui.calendar.events_for_date(sel, tz_off, &mut idxs);
                    if cnt == 0 {
                        draw_elevated_card(surf, 48, 1136, CONTENT_W, 180, RADIUS_L, pal.surface_alt, false, false, pal);
                        draw_string_aa(surf, 76, 1172, "No events on selected date", pal.text0, pal.surface_alt, sc);
                        draw_string_aa(surf, 76, 1232, "Tap + New above to add an event with reminder", pal.text1, pal.surface_alt, 2);
                    } else {
                        for (idx, &t) in targets.iter().enumerate() {
                            if let UiAction::CalOpenDetail(eid) = t.action {
                                if let Some(ev) = ui.calendar.find_by_id(eid) {
                                    render_cal_event_card(surf, t, ev, tz_off, false, cap == Some(idx), k_focus == Some(idx), sc, pal);
                                }
                            }
                        }
                    }
                }
                CalView::Week => {
                    let wk_start = sel.week_start_sunday();
                    let mut wb = [0u8; 24];
                    draw_string_centered_aa(surf, 176, 326, 364, 48, format_civil_date(wk_start, &mut wb), pal.text0, pal.base0, 2);

                    for (idx, &t) in targets.iter().enumerate() {
                        if let UiAction::CalSelectDate(d) = t.action {
                            let is_sel = d == sel;
                            let is_today = today_opt == Some(d);
                            let has_ev = ui.calendar.has_events_on_date(d, tz_off);
                            let bg = if is_sel {
                                pal.accent
                            } else if is_today {
                                pal.saffron_soft
                            } else {
                                pal.base1
                            };
                            let fg = if is_sel { pal.on_accent } else { pal.text0 };
                            fill_rounded_rect(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, bg);
                            draw_string_centered_aa(surf, t.x as usize, t.y as usize + 14, t.w as usize, 28, d.weekday_short(), fg, bg, 2);
                            let mut db = [0u8; 4];
                            draw_string_centered_aa(surf, t.x as usize, t.y as usize + 46, t.w as usize, 36, format_day_num(d.day, &mut db), fg, bg, sc);
                            if has_ev {
                                fill_rounded_rect(surf, t.x as usize + (t.w as usize / 2) - 10, t.y as usize + 86, 20, 8, 4, if is_sel { pal.saffron } else { pal.accent });
                            }
                            if k_focus == Some(idx) {
                                draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 3, pal.border_focus);
                            }
                        }
                    }

                    draw_string_aa(surf, 48, 548, "Week Schedule", pal.text0, pal.base0, sc);
                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    let cnt = ui.calendar.events_in_range(wk_start, 7, tz_off, &mut idxs);
                    if cnt == 0 {
                        draw_elevated_card(surf, 48, 604, CONTENT_W, 180, RADIUS_L, pal.surface_alt, false, false, pal);
                        draw_string_aa(surf, 76, 642, "No events scheduled this week", pal.text0, pal.surface_alt, sc);
                        draw_string_aa(surf, 76, 700, "Select any day above or tap + New", pal.text1, pal.surface_alt, 2);
                    } else {
                        for (idx, &t) in targets.iter().enumerate() {
                            if let UiAction::CalOpenDetail(eid) = t.action {
                                if let Some(ev) = ui.calendar.find_by_id(eid) {
                                    render_cal_event_card(surf, t, ev, tz_off, true, cap == Some(idx), k_focus == Some(idx), sc, pal);
                                }
                            }
                        }
                    }
                }
                CalView::Day => {
                    let mut db = [0u8; 24];
                    let d_s = format_civil_date(sel, &mut db);
                    draw_string_centered_aa(surf, 176, 326, 364, 48, sel.month_short(), pal.text0, pal.base0, sc);
                    draw_elevated_card(surf, 48, 412, CONTENT_W, 92, RADIUS_L, pal.surface_alt, false, false, pal);
                    draw_string_aa(surf, 76, 440, d_s, pal.text0, pal.surface_alt, sc);
                    let mut cnt_b = [0u8; 40];
                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    let cnt = ui.calendar.events_for_date(sel, tz_off, &mut idxs);
                    let cnt_s = format_count_label("", cnt, " events", &mut cnt_b);
                    draw_pill_badge(surf, 780, 438, 40, cnt_s, pal.accent_soft, pal.accent, 2);

                    if cnt == 0 {
                        draw_elevated_card(surf, 48, 528, CONTENT_W, 196, RADIUS_L, pal.base1, false, false, pal);
                        draw_string_aa(surf, 76, 568, "No events on this day", pal.text0, pal.base1, sc);
                        draw_string_aa(surf, 76, 628, "Tap + New to create a timed or midnight-crossing event", pal.text1, pal.base1, 2);
                    } else {
                        for (idx, &t) in targets.iter().enumerate() {
                            if let UiAction::CalOpenDetail(eid) = t.action {
                                if let Some(ev) = ui.calendar.find_by_id(eid) {
                                    render_cal_event_card(surf, t, ev, tz_off, false, cap == Some(idx), k_focus == Some(idx), sc, pal);
                                }
                            }
                        }
                    }
                }
                CalView::Agenda => {
                    draw_string_aa(surf, 48, 330, "Upcoming Schedule", pal.text0, pal.base0, sc);
                    let anchor = sel.at_local_hm_to_utc(0, 0, tz_off);
                    let mut idxs = [0usize; MAX_CAL_EVENTS];
                    let cnt = ui.calendar.upcoming_events(anchor, &mut idxs);
                    if cnt == 0 {
                        draw_elevated_card(surf, 48, 416, CONTENT_W, 196, RADIUS_L, pal.base1, false, false, pal);
                        draw_string_aa(surf, 76, 456, "Agenda is clear", pal.text0, pal.base1, sc);
                        draw_string_aa(surf, 76, 514, "No events from selected date onward - tap + New", pal.text1, pal.base1, 2);
                    } else {
                        for (idx, &t) in targets.iter().enumerate() {
                            if let UiAction::CalOpenDetail(eid) = t.action {
                                if let Some(ev) = ui.calendar.find_by_id(eid) {
                                    render_cal_event_card(surf, t, ev, tz_off, true, cap == Some(idx), k_focus == Some(idx), sc, pal);
                                }
                            }
                        }
                    }

                    // Honest Persistence & Reminder Boundary Card (`y = 1512..1644`)
                    draw_elevated_card(surf, 48, 1512, CONTENT_W, 132, RADIUS_L, pal.surface_alt, false, false, pal);
                    let mut cb = [0u8; 10];
                    let c_hex = format_hex32_buf(ui.calendar.saved_crc32c as u64, &mut cb);
                    let cal_store_lbl = if ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent {
                        "Storage: IndFS WAL + VirtIO-BLK (Persistent)"
                    } else {
                        "Storage: RAM Session + CRC32C (UFS Write-Locked)"
                    };
                    draw_string_aa(surf, 76, 1536, cal_store_lbl, pal.text0, pal.surface_alt, 2);
                    draw_mono_string(surf, 76, 1584, "CRC32C:", pal.text1, 2);
                    draw_mono_string(surf, 212, 1584, c_hex, pal.accent, 2);
                    draw_string_aa(
                        surf,
                        440,
                        1584,
                        if ui.today_valid { "Reminders: Live while active" } else { "Reminders: Wall clock unset" },
                        if ui.today_valid { pal.ok } else { pal.warn },
                        pal.surface_alt,
                        2,
                    );
                }
                _ => {}
            }
        }
        CalView::Detail(eid) => {
            draw_elevated_card(surf, 48, 228, CONTENT_W, 552, RADIUS_L, pal.base1, false, false, pal);
            if let Some(ev) = ui.calendar.find_by_id(eid) {
                draw_string_aa(surf, 76, 260, ev.title_str(), pal.text0, pal.base1, 4);
                if ev.crosses_midnight(tz_off) {
                    draw_pill_badge(surf, 76, 326, 40, "Crosses Midnight", pal.saffron_soft, pal.saffron, 2);
                }
                let mut sb = [0u8; 32];
                let mut eb = [0u8; 32];
                draw_string_aa(surf, 76, 396, "Start:", pal.text1, pal.base1, 2);
                draw_string_aa(surf, 240, 396, format_date_and_hm(ev.start_utc_sec, tz_off, &mut sb), pal.text0, pal.base1, 2);
                draw_string_aa(surf, 76, 452, "End:", pal.text1, pal.base1, 2);
                draw_string_aa(surf, 240, 452, format_date_and_hm(ev.end_utc_sec, tz_off, &mut eb), pal.text0, pal.base1, 2);
                draw_string_aa(surf, 76, 512, "Location:", pal.text1, pal.base1, 2);
                draw_string_aa(
                    surf, 240, 512,
                    if ev.location_len > 0 { ev.location_str() } else { "None" },
                    pal.text0, pal.base1, 2,
                );
                draw_string_aa(surf, 76, 572, "Notes:", pal.text1, pal.base1, 2);
                draw_string_aa(
                    surf, 240, 572,
                    if ev.notes_len > 0 { ev.notes_str() } else { "None" },
                    pal.text0, pal.base1, 2,
                );
                draw_string_aa(surf, 76, 636, "Reminder:", pal.text1, pal.base1, 2);
                let rem_status = if ev.reminder_mins.is_none() {
                    "Off"
                } else if ev.reminder_fired {
                    "Fired in current session"
                } else if ui.today_valid {
                    CalendarEvent::reminder_label(ev.reminder_mins)
                } else {
                    "Pending wall clock (Time Unset)"
                };
                draw_string_aa(surf, 240, 636, rem_status, pal.accent, pal.base1, 2);
                draw_string_aa(surf, 76, 704, tz.label(), pal.text1, pal.base1, 2);
            } else {
                draw_string_aa(surf, 76, 300, "Event no longer exists", pal.alert, pal.base1, sc);
            }

            for idx in 4usize..targets.len() {
                let t = targets[idx];
                let role = match t.action {
                    UiAction::CalEditEvent(_) => ButtonRole::Primary,
                    UiAction::CalDeleteEvent(_) => ButtonRole::Destructive,
                    _ => ButtonRole::Secondary,
                };
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 38, t.label,
                    role, cap == Some(idx), k_focus == Some(idx), sc, pal,
                );
            }
        }
        CalView::Editor => {
            // Active Field Tabs (`targets[4..=6]`)
            for idx in 4usize..=6 {
                let t = targets[idx];
                let active = matches!(
                    (idx, ui.calendar.draft.active_field),
                    (4, CalEditorField::Title)
                        | (5, CalEditorField::Location)
                        | (6, CalEditorField::Notes)
                );
                draw_pill_button(
                    surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 36, t.label,
                    if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx), k_focus == Some(idx), 2, pal,
                );
            }

            // Draft Text Card (`y = 308..490`)
            draw_elevated_card(surf, 48, 308, CONTENT_W, 182, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, 76, 326, "Title:", pal.text1, pal.base1, 2);
            draw_string_aa(
                surf, 240, 326,
                if ui.calendar.draft.title_len > 0 { ui.calendar.draft.title_str() } else { "(tap chip below)" },
                if ui.calendar.draft.title_len > 0 { pal.text0 } else { pal.warn },
                pal.base1, 2,
            );
            draw_string_aa(surf, 76, 380, "Location:", pal.text1, pal.base1, 2);
            draw_string_aa(
                surf, 240, 380,
                if ui.calendar.draft.location_len > 0 { ui.calendar.draft.location_str() } else { "Optional" },
                pal.text0, pal.base1, 2,
            );
            draw_string_aa(surf, 76, 434, "Notes:", pal.text1, pal.base1, 2);
            draw_string_aa(
                surf, 240, 434,
                if ui.calendar.draft.notes_len > 0 { ui.calendar.draft.notes_str() } else { "Optional" },
                pal.text0, pal.base1, 2,
            );

            // Start & End Readouts
            let mut sb = [0u8; 32];
            let mut eb = [0u8; 32];
            draw_string_aa(surf, 48, 702, "Start:", pal.text1, pal.base0, 2);
            draw_string_aa(surf, 180, 702, format_date_and_hm(ui.calendar.draft.start_utc_sec, tz_off, &mut sb), pal.text0, pal.base0, 2);

            draw_string_aa(surf, 48, 868, "End:", pal.text1, pal.base0, 2);
            let bad_range = ui.calendar.draft.end_utc_sec <= ui.calendar.draft.start_utc_sec;
            draw_string_aa(
                surf, 180, 868,
                format_date_and_hm(ui.calendar.draft.end_utc_sec, tz_off, &mut eb),
                if bad_range { pal.alert } else { pal.text0 },
                pal.base0, 2,
            );
            if bad_range {
                draw_pill_badge(surf, 720, 862, 36, "End <= Start!", pal.alert, pal.on_accent, 2);
            }

            // Render Editor Buttons (`targets[7..]`)
            for idx in 7usize..targets.len() {
                let t = targets[idx];
                if matches!(t.action, UiAction::CalEditorCycleReminder) {
                    draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, cap == Some(idx), k_focus == Some(idx), pal);
                    draw_string_aa(surf, t.x as usize + 28, t.y as usize + 26, "Reminder Alert", pal.text0, pal.base1, sc);
                    draw_right_aligned_str(
                        surf, t.x as usize + t.w as usize - 28, t.y as usize + 26, 360,
                        CalendarEvent::reminder_label(ui.calendar.draft.reminder_mins),
                        pal.accent, pal.base1, sc,
                    );
                } else {
                    let role = match t.action {
                        UiAction::CalEditorSave => ButtonRole::Primary,
                        UiAction::CalEditorBackspace | UiAction::CalEditorClearField => ButtonRole::Destructive,
                        UiAction::CalEditorAppend(_) => ButtonRole::Secondary,
                        _ => ButtonRole::Chip,
                    };
                    draw_pill_button(
                        surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, 32, t.label,
                        role, cap == Some(idx), k_focus == Some(idx), 2, pal,
                    );
                }
            }

            if let Some(err) = ui.calendar.draft.error {
                draw_string_centered_aa(surf, 64, 1142, 952, 40, err.label(), pal.alert, pal.base0, 2);
            }
        }
    }

    draw_string_centered_aa(surf, 100, 1666, 880, 44, ui.status_banner, pal.text1, pal.base0, 2);
}

fn format_text_with_cursor<'a>(val: &str, show_cursor: bool, max_chars: usize, buf: &'a mut [u8; 44]) -> &'a str {
    let mut len = 0usize;
    let take = val.len().min(max_chars).min(buf.len().saturating_sub(2));
    buf[..take].copy_from_slice(&val.as_bytes()[..take]);
    len += take;
    if show_cursor && len < buf.len() {
        buf[len] = b'_';
        len += 1;
    }
    core::str::from_utf8(&buf[..len]).unwrap_or("")
}

fn render_text_keyboard<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    fill_rounded_rect(surf, 20, 1720, HANOIP_WIDTH - 40, 520, RADIUS_XL, pal.surface_alt);
    draw_rounded_ring(surf, 20, 1720, HANOIP_WIDTH - 40, 520, RADIUS_XL, 2, pal.border_subtle);

    for (idx, &t) in targets.iter().enumerate() {
        let is_kbd = matches!(
            t.action,
            UiAction::TextKeyChar(_)
                | UiAction::TextKeyBackspace
                | UiAction::TextKeyClear
                | UiAction::TextKeyToggleSymbols
                | UiAction::TextKeyDone
        );
        if !is_kbd {
            continue;
        }
        let role = match t.action {
            UiAction::TextKeyDone => ButtonRole::Primary,
            _ => ButtonRole::Secondary,
        };
        draw_pill_button(
            surf,
            t.x as usize,
            t.y as usize,
            t.w as usize,
            t.h as usize,
            RADIUS_M,
            t.label,
            role,
            cap == Some(idx),
            k_focus == Some(idx),
            2,
            pal,
        );
    }
}

fn render_contacts_app<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    let sc = ui.text_scale().body_scale().min(3);
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };

    let mut sub_buf = [0u8; 40];
    match ui.contacts.view {
        ContactsView::List => {
            let sub = if ui.contacts.is_loading {
                "Loading IndFS address book..."
            } else if ui.contacts.active_count() == 0 {
                "No contacts saved (IndFS persisted)"
            } else {
                format_count_label("", ui.contacts.active_count(), " contacts saved", &mut sub_buf)
            };
            render_screen_title(surf, ui.screen.title(ui.locale()), Some(sub), ui, pal);

            for &(act, role) in &[
                (UiAction::ContactsOpenVcf, ButtonRole::Secondary),
                (UiAction::ContactsNew, ButtonRole::Primary),
            ] {
                if let Some((idx, t)) = find_target_by_action(targets, act) {
                    if t.y < 220 {
                        draw_pill_button(
                            surf,
                            t.x as usize,
                            t.y as usize,
                            t.w as usize,
                            t.h as usize,
                            36,
                            t.label,
                            role,
                            cap == Some(idx),
                            k_focus == Some(idx),
                            2,
                            pal,
                        );
                    }
                }
            }

            if let Some((idx, sb)) = find_target_by_action(targets, UiAction::ContactsToggleSearch) {
                let pressed = cap == Some(idx) || k_focus == Some(idx);
                draw_elevated_card(
                    surf,
                    sb.x as usize,
                    sb.y as usize,
                    sb.w as usize,
                    sb.h as usize,
                    RADIUS_M,
                    pal.base1,
                    pressed,
                    ui.contacts.search_active,
                    pal,
                );
                if ui.contacts.search_active {
                    draw_rounded_ring(surf, sb.x as usize, sb.y as usize, sb.w as usize, sb.h as usize, RADIUS_M, 3, pal.border_focus);
                }
                let q = ui.contacts.search_str();
                if q.is_empty() && !ui.contacts.search_active {
                    draw_string_aa(surf, sb.x as usize + 28, sb.y as usize + 30, "Search name, phone, email, notes...", pal.text1, pal.base1, 2);
                } else {
                    let mut qb = [0u8; 44];
                    let disp = format_text_with_cursor(q, ui.contacts.search_active, 24, &mut qb);
                    draw_string_aa(surf, sb.x as usize + 28, sb.y as usize + 28, disp, pal.text0, pal.base1, sc);
                }
            }
            if let Some((idx, clr)) = find_target_by_action(targets, UiAction::ContactsSearchClear) {
                draw_pill_button(
                    surf,
                    clr.x as usize,
                    clr.y as usize,
                    clr.w as usize,
                    clr.h as usize,
                    RADIUS_M,
                    clr.label,
                    ButtonRole::Secondary,
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }

            for &grp in ContactGroup::ALL.iter() {
                if let Some((idx, t)) = find_target_by_action(targets, UiAction::ContactsSetGroup(grp)) {
                    let active = ui.contacts.filter_group == grp;
                    draw_pill_button(
                        surf,
                        t.x as usize,
                        t.y as usize,
                        t.w as usize,
                        t.h as usize,
                        32,
                        t.label,
                        if active { ButtonRole::Primary } else { ButtonRole::Secondary },
                        cap == Some(idx),
                        k_focus == Some(idx),
                        2,
                        pal,
                    );
                }
            }

            if let Some((idx, fav_btn)) = find_target_by_action(targets, UiAction::ContactsToggleFavFilter) {
                draw_pill_button(
                    surf,
                    fav_btn.x as usize,
                    fav_btn.y as usize,
                    fav_btn.w as usize,
                    fav_btn.h as usize,
                    28,
                    fav_btn.label,
                    if ui.contacts.favorites_only { ButtonRole::Primary } else { ButtonRole::Secondary },
                    cap == Some(idx),
                    k_focus == Some(idx),
                    2,
                    pal,
                );
            }
            for &act in &[UiAction::ContactsStepPage(-1), UiAction::ContactsStepPage(1)] {
                if let Some((idx, pg)) = find_target_by_action(targets, act) {
                    draw_pill_button(
                        surf,
                        pg.x as usize,
                        pg.y as usize,
                        pg.w as usize,
                        pg.h as usize,
                        28,
                        pg.label,
                        ButtonRole::Secondary,
                        cap == Some(idx),
                        k_focus == Some(idx),
                        2,
                        pal,
                    );
                }
            }

            let mut matched = [0usize; MAX_CONTACTS];
            let cnt = ui.contacts.filtered_indices(&mut matched);
            let mut m_buf = [0u8; 40];
            let m_lbl = format_count_label("Matches: ", cnt, "", &mut m_buf);
            draw_string_aa(surf, 356, 434, m_lbl, pal.text1, pal.base0, 2);

            if ui.contacts.is_loading {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 524, CONTENT_W, 240, RADIUS_L, pal.base1, false, false, pal);
                draw_string_centered_aa(surf, 60, 596, 960, 44, "Loading contacts from IndFS...", pal.text0, pal.base1, sc);
            } else if cnt == 0 {
                draw_elevated_card(surf, SCREEN_MARGIN_X, 524, CONTENT_W, 396, RADIUS_L, pal.base1, false, false, pal);
                let (head, desc) = if ui.contacts.active_count() == 0 {
                    ("No contacts yet", "Create a contact or import a .vcf vCard 3.0 file")
                } else {
                    ("No matching contacts", "Try clearing your search text or group filter")
                };
                draw_string_centered_aa(surf, 60, 582, 960, 48, head, pal.text0, pal.base1, sc);
                draw_string_centered_aa(surf, 60, 650, 960, 40, desc, pal.text1, pal.base1, 2);
                for (idx, &t) in targets.iter().enumerate() {
                    if t.y >= 700 && matches!(t.action, UiAction::ContactsNew | UiAction::ContactsOpenVcf) {
                        let role = if matches!(t.action, UiAction::ContactsNew) {
                            ButtonRole::Primary
                        } else {
                            ButtonRole::Secondary
                        };
                        draw_pill_button(
                            surf,
                            t.x as usize,
                            t.y as usize,
                            t.w as usize,
                            t.h as usize,
                            RADIUS_M,
                            t.label,
                            role,
                            cap == Some(idx),
                            k_focus == Some(idx),
                            2,
                            pal,
                        );
                    }
                }
            } else {
                for (idx, &t) in targets.iter().enumerate() {
                    if let UiAction::ContactsOpenDetail(cid) = t.action {
                        let Some(c) = ui.contacts.find(cid) else {
                            continue;
                        };
                        let pressed = cap == Some(idx);
                        let bg = if pressed { pal.accent_soft } else { pal.base1 };
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_L, pal.base1, pressed, k_focus == Some(idx), pal);

                        let av_bg = if c.favorite { pal.saffron_soft } else { pal.accent_soft };
                        let av_fg = if c.favorite { pal.saffron } else { pal.accent };
                        fill_rounded_rect(surf, t.x as usize + 22, t.y as usize + 22, 92, 92, 46, av_bg);
                        let mut ibuf = [0u8; 2];
                        let init = c.initials(&mut ibuf);
                        draw_string_centered_aa(surf, t.x as usize + 22, t.y as usize + 44, 92, 48, init, av_fg, av_bg, sc);

                        let mut nbuf = [0u8; 44];
                        let n_pv = truncate_ascii_preview(c.name_str(), 24, &mut nbuf);
                        draw_string_aa(surf, t.x as usize + 136, t.y as usize + 22, n_pv, pal.text0, bg, sc);

                        if c.favorite {
                            draw_pill_badge(surf, t.x as usize + t.w as usize - 280, t.y as usize + 24, 36, "FAV", pal.saffron_soft, pal.saffron, 2);
                        }
                        draw_pill_badge(surf, t.x as usize + t.w as usize - 172, t.y as usize + 24, 36, c.group.filter_label(), pal.surface_alt, pal.text1, 2);

                        let sub_line = if !c.phone_str().is_empty() {
                            c.phone_str()
                        } else {
                            c.email_str()
                        };
                        let mut pbuf = [0u8; 44];
                        let p_pv = truncate_ascii_preview(sub_line, 34, &mut pbuf);
                        draw_string_aa(surf, t.x as usize + 136, t.y as usize + 78, p_pv, pal.text1, bg, 2);
                    }
                }
            }

            if ui.contacts.search_active {
                render_text_keyboard(surf, ui, targets, pal);
            } else {
                draw_string_centered_aa(surf, 80, 1996, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
            }
        }
        ContactsView::Detail(cid) => {
            render_screen_title(surf, "Contact", Some("Stored in IndFS contacts.db"), ui, pal);
            draw_elevated_card(surf, SCREEN_MARGIN_X, 232, CONTENT_W, 504, RADIUS_L, pal.base1, false, false, pal);

            if let Some(c) = ui.contacts.find(cid) {
                let av_bg = if c.favorite { pal.saffron_soft } else { pal.accent_soft };
                let av_fg = if c.favorite { pal.saffron } else { pal.accent };
                fill_rounded_rect(surf, SCREEN_MARGIN_X + 32, 268, 108, 108, 54, av_bg);
                let mut ibuf = [0u8; 2];
                draw_string_centered_aa(surf, SCREEN_MARGIN_X + 32, 294, 108, 56, c.initials(&mut ibuf), av_fg, av_bg, sc);

                let mut nbuf = [0u8; 44];
                let name_pv = truncate_ascii_preview(c.name_str(), 22, &mut nbuf);
                draw_string_aa(surf, SCREEN_MARGIN_X + 164, 278, name_pv, pal.text0, pal.base1, sc);
                draw_pill_badge(surf, SCREEN_MARGIN_X + 164, 340, 40, c.group.label(), pal.surface_alt, pal.text1, 2);
                if c.favorite {
                    draw_pill_badge(surf, SCREEN_MARGIN_X + 360, 340, 40, "Favorite", pal.saffron_soft, pal.saffron, 2);
                }

                let rows: [(&str, &str); 3] = [
                    ("Phone", if c.phone_str().is_empty() { "Not set" } else { c.phone_str() }),
                    ("Email", if c.email_str().is_empty() { "Not set" } else { c.email_str() }),
                    ("Notes", if c.notes_str().is_empty() { "None" } else { c.notes_str() }),
                ];
                for (i, &(k, v)) in rows.iter().enumerate() {
                    let ry = 420 + i * 98;
                    surf.fill_rect(SCREEN_MARGIN_X + 28, ry - 12, CONTENT_W - 56, 1, pal.border_subtle);
                    draw_string_aa(surf, SCREEN_MARGIN_X + 32, ry, k, pal.text1, pal.base1, 2);
                    let mut vbuf = [0u8; 44];
                    let v_pv = truncate_ascii_preview(v, 30, &mut vbuf);
                    draw_right_aligned_str(surf, SCREEN_MARGIN_X + CONTENT_W - 32, ry, 680, v_pv, pal.text0, pal.base1, 2);
                }
            } else {
                draw_string_centered_aa(surf, 64, 440, 952, 48, "Contact not found", pal.alert, pal.base1, sc);
            }

            for (idx, &t) in targets.iter().enumerate() {
                let role = match t.action {
                    UiAction::ContactsEdit(_) => ButtonRole::Primary,
                    UiAction::ContactsDelete(_) => ButtonRole::Destructive,
                    UiAction::ContactsToggleFavorite(_)
                    | UiAction::ContactsExportSingleVcf(_)
                    | UiAction::ContactsCloseSubView => ButtonRole::Secondary,
                    _ => continue,
                };
                draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }

            draw_elevated_card(surf, SCREEN_MARGIN_X, 1184, CONTENT_W, 180, RADIUS_L, pal.surface_alt, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1218, "Cryptographic Delete & Privacy", pal.text0, pal.surface_alt, 2);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 1268, "Delete zeroes all field bytes before freeing slot in IndFS.", pal.text1, pal.surface_alt, 2);
            draw_string_centered_aa(surf, 80, 1412, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
        }
        ContactsView::Editor => {
            let heading = if ui.contacts.editing_id.is_some() {
                "Edit Contact"
            } else {
                "New Contact"
            };
            render_screen_title(surf, heading, Some("Tap a field below to edit"), ui, pal);

            for (idx, &t) in targets.iter().enumerate() {
                match t.action {
                    UiAction::ContactsSetField(field) => {
                        let active = ui.contacts.active_field == field;
                        let bg = if active { pal.accent_soft } else { pal.base1 };
                        draw_elevated_card(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, bg, cap == Some(idx), active, pal);
                        if active {
                            draw_rounded_ring(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, 3, pal.border_focus);
                        }
                        let fld_lbl = if field == ContactField::Name { "Name *" } else { field.label() };
                        draw_string_aa(surf, t.x as usize + 24, t.y as usize + 16, fld_lbl, if active { pal.accent } else { pal.text1 }, bg, 2);
                        let raw = ui.contacts.draft_field_str(field);
                        if raw.is_empty() && !active {
                            let hint = match field {
                                ContactField::Name => "Required contact name",
                                ContactField::Phone => "Optional phone (e.g. +91...)",
                                ContactField::Email => "Optional email (user@domain)",
                                ContactField::Notes => "Optional notes",
                            };
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 56, hint, pal.text1, bg, 2);
                        } else {
                            let mut fb = [0u8; 44];
                            let val = format_text_with_cursor(raw, active, 32, &mut fb);
                            draw_string_aa(surf, t.x as usize + 24, t.y as usize + 54, val, pal.text0, bg, 2);
                        }
                    }
                    UiAction::ContactsCycleDraftGroup => {
                        let mut gbuf = [0u8; 44];
                        let gl = ui.contacts.draft_group.label();
                        let mut pos = 0usize;
                        for seg in ["Group: ", gl] {
                            for &b in seg.as_bytes() {
                                if pos < gbuf.len() {
                                    gbuf[pos] = b;
                                    pos += 1;
                                }
                            }
                        }
                        let lbl = core::str::from_utf8(&gbuf[..pos]).unwrap_or("Group");
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, lbl, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::ContactsToggleDraftFav => {
                        let lbl = if ui.contacts.draft_favorite {
                            "Favorite: Starred"
                        } else {
                            "Favorite: Off"
                        };
                        let role = if ui.contacts.draft_favorite { ButtonRole::Primary } else { ButtonRole::Secondary };
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, lbl, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::ContactsSaveDraft => {
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, ButtonRole::Primary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    UiAction::ContactsCancelEdit => {
                        draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, ButtonRole::Secondary, cap == Some(idx), k_focus == Some(idx), 2, pal);
                    }
                    _ => {}
                }
            }

            if let Some(err) = ui.contacts.last_error {
                draw_string_centered_aa(surf, 64, 1004, 952, 44, err, pal.alert, pal.base0, 2);
            } else {
                draw_string_centered_aa(surf, 64, 1004, 952, 44, ui.status_banner, pal.text1, pal.base0, 2);
            }
            render_text_keyboard(surf, ui, targets, pal);
        }
        ContactsView::VcfSheet => {
            render_screen_title(surf, "vCard (.vcf)", Some("vCard 3.0 zero-heap export & import"), ui, pal);
            draw_elevated_card(surf, SCREEN_MARGIN_X, 232, CONTENT_W, 716, RADIUS_L, pal.base1, false, false, pal);
            draw_string_aa(surf, SCREEN_MARGIN_X + 28, 260, "vCard 3.0 Buffer", pal.text0, pal.base1, sc);
            let mut b_buf = [0u8; 40];
            let b_lbl = format_count_label("", ui.contacts.vcf_last_bytes, " bytes", &mut b_buf);
            draw_pill_badge(surf, SCREEN_MARGIN_X + 760, 260, 40, b_lbl, pal.accent_soft, pal.accent, 2);
            surf.fill_rect(SCREEN_MARGIN_X + 24, 316, CONTENT_W - 48, 1, pal.border_subtle);

            let vcf_txt = ui.contacts.vcf_preview_str();
            if vcf_txt.is_empty() {
                draw_string_centered_aa(surf, 64, 520, 952, 44, "No vCard exported yet", pal.text1, pal.base1, sc);
                draw_string_centered_aa(surf, 64, 584, 952, 40, "Use Export All or Import Sample below", pal.text1, pal.base1, 2);
            } else {
                for (row, line) in vcf_txt.lines().take(12).enumerate() {
                    let trimmed = if line.len() > 46 { &line[..46] } else { line };
                    draw_mono_string(surf, SCREEN_MARGIN_X + 28, 344 + row * 46, trimmed, pal.text0, 2);
                }
            }

            for (idx, &t) in targets.iter().enumerate() {
                let role = match t.action {
                    UiAction::ContactsExportAllVcf => ButtonRole::Primary,
                    UiAction::ContactsRoundtripVcf
                    | UiAction::ContactsImportSampleVcf
                    | UiAction::ContactsCloseSubView => ButtonRole::Secondary,
                    _ => continue,
                };
                draw_pill_button(surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label, role, cap == Some(idx), k_focus == Some(idx), 2, pal);
            }
            draw_string_centered_aa(surf, 80, 1510, 920, 44, ui.status_banner, pal.text1, pal.base0, 2);
        }
    }
}

fn render_gesture_feedback<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    pal: &ThemePalette,
) {
    if !gesture_feedback_visible(ui) {
        return;
    }
    let cy = (ui.pointer_y as usize).clamp(160, NAV_BAR_Y.saturating_sub(120));
    match ui.active_gesture {
        ActiveGestureKind::BottomNav => {
            let y_top = NAV_BAR_Y.saturating_sub(92);
            let lbl = if ui.gesture_committed {
                "Recents ready"
            } else if ui.gesture_hold_start_ms.is_some() {
                "Hold -> Recents"
            } else {
                "Swipe up -> Home"
            };
            fill_rounded_rect(surf, 372, y_top, 336, 56, 28, pal.accent);
            draw_string_centered_aa(surf, 384, y_top + 10, 312, 36, lbl, pal.on_accent, pal.accent, 2);
            fill_rounded_rect(surf, 460, NAV_BAR_Y.saturating_sub(26), 160, 8, 4, pal.accent);
        }
        ActiveGestureKind::PanelDismiss => {
            let y_top = NAV_BAR_Y.saturating_sub(92);
            let lbl = if ui.screen == ShellScreen::QuickSettings && ui.shade_expanded {
                "Swipe up -> Collapse"
            } else {
                "Swipe up -> Dismiss"
            };
            fill_rounded_rect(surf, 372, y_top, 336, 56, 28, pal.surface_alt);
            draw_rounded_ring(surf, 372, y_top, 336, 56, 28, 3, pal.accent);
            draw_string_centered_aa(surf, 384, y_top + 10, 312, 36, lbl, pal.accent, pal.surface_alt, 2);
        }
        ActiveGestureKind::EdgeBackLeft => {
            let y0 = cy.saturating_sub(56);
            fill_rounded_rect(surf, 0, y0, 68, 112, 28, pal.accent);
            draw_icon(surf, 16, cy.saturating_sub(17), 34, IconKind::BackChevron, pal.on_accent);
        }
        ActiveGestureKind::EdgeBackRight => {
            let y0 = cy.saturating_sub(56);
            fill_rounded_rect(surf, HANOIP_WIDTH.saturating_sub(68), y0, 68, 112, 28, pal.accent);
            draw_icon(
                surf,
                HANOIP_WIDTH.saturating_sub(52),
                cy.saturating_sub(17),
                34,
                IconKind::BackChevron,
                pal.on_accent,
            );
        }
        ActiveGestureKind::TopShade => {
            let lbl = if ui.screen == ShellScreen::QuickSettings {
                "Pull -> Expand Controls"
            } else {
                "Pull -> Quick Controls"
            };
            fill_rounded_rect(surf, 372, 98, 336, 44, 22, pal.accent);
            draw_string_centered_aa(surf, 384, 104, 312, 32, lbl, pal.on_accent, pal.accent, 2);
        }
        ActiveGestureKind::None | ActiveGestureKind::SurfaceControl => {}
    }
}

/// Renders active Ind OS Shell screen via pure `PixelSurface` (`zero unsafe`).
pub fn render_shell_frame<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
) {
    let pal = ui.settings.effective_palette();
    surf.fill_rect(0, 0, HANOIP_WIDTH, HANOIP_HEIGHT, pal.base0);

    render_status_only(surf, ui, snap);
    let targets = layout_targets(ui);
    let t_slice = targets.slice();

    match ui.screen {
        ShellScreen::Home => render_home_screen(surf, ui, snap, t_slice, &pal),
        ShellScreen::AppLauncher => render_app_launcher(surf, ui, t_slice, &pal),
        ShellScreen::QuickSettings => render_quick_settings(surf, ui, snap, t_slice, &pal),
        ShellScreen::Notifications => render_notifications_screen(surf, ui, t_slice, &pal),
        ShellScreen::Settings => render_settings(surf, ui, snap, t_slice, &pal),
        ShellScreen::Recents => render_recents(surf, ui, t_slice, &pal),
        ShellScreen::NotesApp => render_notes_app(surf, ui, t_slice, &pal),
        ShellScreen::WhyExplorer => render_why_explorer(surf, ui, t_slice, &pal),
        ShellScreen::AboutDevice => render_about(surf, ui, snap, t_slice, &pal),
        ShellScreen::HardwareDiagnostics => render_diagnostics(surf, ui, snap, t_slice, &pal),
        ShellScreen::DisplayTest => render_display_test(surf, ui, t_slice, &pal),
        ShellScreen::TouchTest => render_touch_test(surf, ui, t_slice, &pal),
        ShellScreen::ClockApp => render_clock_app(surf, ui, snap, t_slice, &pal),
        ShellScreen::CalculatorApp => render_calculator_app(surf, ui, t_slice, &pal),
        ShellScreen::CalendarApp => render_calendar_app(surf, ui, t_slice, &pal),
        ShellScreen::ContactsApp => render_contacts_app(surf, ui, t_slice, &pal),
    }

    let captured_nav = match ui.captured_target_idx {
        Some(1) => Some(0),
        Some(2) => Some(1),
        Some(3) => Some(2),
        _ => None,
    };
    draw_navigation_bar(
        surf,
        ui.nav_depth > 0 || ui.screen != ShellScreen::Home,
        ui.screen == ShellScreen::Home,
        ui.screen == ShellScreen::AppLauncher,
        captured_nav,
        &pal,
    );

    render_gesture_feedback(surf, ui, &pal);

    if ui.pointer_k58 && !t_slice.is_empty() {
        let f = t_slice[ui.focus_idx % t_slice.len()];
        draw_rounded_ring(surf, f.x as usize, f.y as usize, f.w as usize, f.h as usize, RADIUS_M, 3, pal.border_focus);
    }

    if ui.is_scope_enforced(ConsentScope::DisplayOverlay)
        && (ui.reticle_mode() == ShellReticleMode::Always || ui.pointer_down || ui.pointer_k58)
    {
        draw_pointer_reticle(
            surf,
            ui.pointer_x as usize,
            ui.pointer_y as usize,
            ui.pointer_down,
            ui.pointer_real_finger,
            &pal,
        );
    }
}

pub fn render_status_only<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
) {
    let pal = ui.settings.effective_palette();
    let (wall_epoch, _, wall_src) = ui.resolve_wall_time(snap);
    draw_status_bar(
        surf,
        wall_epoch,
        wall_src.is_valid_wall_clock(),
        ui.settings.timezone(),
        ui.settings.clock_24h(),
        snap.touch_ap_ready,
        ui.screen == ShellScreen::Home,
        ui.theme().short_label(),
        ui.notifications.unread_visible_count(),
        ui.notifications.dnd_enabled,
        ui.notifications.ais_mode,
        &pal,
    );
}

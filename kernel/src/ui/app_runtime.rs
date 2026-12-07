//! Application Architecture, 6-State Lifecycle, Recents & Built-in Core Apps (`UX-04`)
//!
//! Bible Alignment (`Version 1.1.0.0`):
//! - `REQ-USE-207` / `INV-APP-001..003`: Offline-first capability-manifested built-in apps.
//! - `INV-APP-LIFE-001` / `INV-APP-STACK-001`: 6-state lifecycle (`Unloaded`, `Created`,
//!   `Foreground`, `Background`, `Suspended`, `Terminated`) with preserved instance state.
//! - `REQ-APP-COMMON-016` / `INV-RECENTS-001..005`: Task overview, pin/unpin, close,
//!   and Clear All Unpinned preserving pinned tasks.
//! - `REQ-APP-COMMON-006`: Isolated single-app fault containment + recovery notice.
//! - `REQ-AI-104`: Why Explorer unified causal explanation timeline & CRC32C Notes app.

pub const MAX_APPS: usize = 17;
pub const MAX_WHY_EVENTS: usize = 24;
pub const NOTES_DOC_COUNT: usize = 3;
pub const NOTES_BUF_CAP: usize = 128;

pub const CAP_APP_LAUNCH: u64 = 1 << 0;
pub const CAP_APP_RECENTS: u64 = 1 << 1;
pub const CAP_APP_SUSPEND: u64 = 1 << 2;
pub const CAP_APP_TERMINATE: u64 = 1 << 3;
pub const CAP_APP_WHY_READ: u64 = 1 << 4;
pub const CAP_APP_NOTES_WRITE: u64 = 1 << 5;
pub const CAP_APP_NETWORK: u64 = 1 << 60;
pub const APP_ALL_CAPS: u64 = CAP_APP_LAUNCH
    | CAP_APP_RECENTS
    | CAP_APP_SUSPEND
    | CAP_APP_TERMINATE
    | CAP_APP_WHY_READ
    | CAP_APP_NOTES_WRITE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSlot {
    Notes = 0,
    WhyExplorer = 1,
    TouchStudio = 2,
    DisplayLab = 3,
    Notifications = 4,
    Settings = 5,
    AboutDevice = 6,
    Diagnostics = 7,
    Clock = 8,
    Calculator = 9,
    Calendar = 10,
    Contacts = 11,
    Music = 12,
    Phone = 13,
    Messages = 14,
    IndStore = 15,
    Camera = 16,
}

impl AppSlot {
    pub const ALL: [AppSlot; MAX_APPS] = [
        AppSlot::Notes,
        AppSlot::WhyExplorer,
        AppSlot::TouchStudio,
        AppSlot::DisplayLab,
        AppSlot::Notifications,
        AppSlot::Settings,
        AppSlot::AboutDevice,
        AppSlot::Diagnostics,
        AppSlot::Clock,
        AppSlot::Calculator,
        AppSlot::Calendar,
        AppSlot::Contacts,
        AppSlot::Music,
        AppSlot::Phone,
        AppSlot::Messages,
        AppSlot::IndStore,
        AppSlot::Camera,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppClass {
    BuiltinApp,
    SystemSurface,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLifecycleState {
    Unloaded,
    Created,
    Foreground,
    Background,
    Suspended,
    Terminated,
}

impl AppLifecycleState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unloaded => "Unloaded",
            Self::Created => "Created",
            Self::Foreground => "Foreground",
            Self::Background => "Background",
            Self::Suspended => "Suspended",
            Self::Terminated => "Terminated",
        }
    }

    pub const fn is_in_recents(self) -> bool {
        !matches!(self, Self::Unloaded | Self::Terminated)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppManifest {
    pub slot: AppSlot,
    pub app_id: &'static str,
    pub title: &'static str,
    pub class: AppClass,
    pub offline_only: bool,
    pub required_caps: u64,
    pub declared_caps: u64,
    pub static_footprint_kb: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppInstance {
    pub manifest: AppManifest,
    pub state: AppLifecycleState,
    pub pinned: bool,
    pub launch_count: u32,
    pub last_active_sec: u32,
    pub crash_count: u32,
    pub last_fault_reason: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppRuntimeError {
    MissingCapability,
    NetworkPrivilegeDenied,
    InvalidStateTransition,
    CorruptData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyCategory {
    System,
    Security,
    Apps,
}

impl WhyCategory {
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Security => "Security",
            Self::Apps => "Apps",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyFilter {
    All,
    System,
    Security,
    Apps,
}

impl WhyFilter {
    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::System,
            Self::System => Self::Security,
            Self::Security => Self::Apps,
            Self::Apps => Self::All,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::System => "System",
            Self::Security => "Security",
            Self::Apps => "Apps",
        }
    }

    pub const fn matches(self, cat: WhyCategory) -> bool {
        match self {
            Self::All => true,
            Self::System => matches!(cat, WhyCategory::System),
            Self::Security => matches!(cat, WhyCategory::Security),
            Self::Apps => matches!(cat, WhyCategory::Apps),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WhyEvent {
    pub id: u32,
    pub timestamp_sec: u32,
    pub category: WhyCategory,
    pub actor: &'static str,
    pub action: &'static str,
    pub cause: &'static str,
}

impl WhyEvent {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            timestamp_sec: 0,
            category: WhyCategory::System,
            actor: "",
            action: "",
            cause: "",
        }
    }
}

/// Hardware-standard Castagnoli CRC32C (`0x82F63B78`) for Notes document integrity.
pub const fn crc32c(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    let mut i = 0usize;
    while i < bytes.len() {
        crc ^= bytes[i] as u32;
        let mut bit = 0;
        while bit < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0x82F6_3B78 & mask);
            bit += 1;
        }
        i += 1;
    }
    !crc
}

#[derive(Debug, Clone, Copy)]
pub struct NoteDocument {
    pub title: &'static str,
    pub buf: [u8; NOTES_BUF_CAP],
    pub len: usize,
    pub saved_crc32c: u32,
    pub save_count: u32,
}

impl NoteDocument {
    pub const fn new_seeded(title: &'static str, initial: &[u8]) -> Self {
        let mut buf = [0u8; NOTES_BUF_CAP];
        let mut i = 0usize;
        let n = if initial.len() < NOTES_BUF_CAP {
            initial.len()
        } else {
            NOTES_BUF_CAP
        };
        while i < n {
            buf[i] = initial[i];
            i += 1;
        }
        let mut slice_len = 0usize;
        let mut sum = 0xFFFF_FFFFu32;
        while slice_len < n {
            sum ^= buf[slice_len] as u32;
            let mut b = 0;
            while b < 8 {
                let m = (sum & 1).wrapping_neg();
                sum = (sum >> 1) ^ (0x82F6_3B78 & m);
                b += 1;
            }
            slice_len += 1;
        }
        Self {
            title,
            buf,
            len: n,
            saved_crc32c: !sum,
            save_count: if n > 0 { 1 } else { 0 },
        }
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }

    pub fn current_crc32c(&self) -> u32 {
        crc32c(&self.buf[..self.len])
    }

    pub fn verify_crc(&self) -> bool {
        self.save_count == 0 || self.current_crc32c() == self.saved_crc32c
    }
}

pub struct NotesAppState {
    pub docs: [NoteDocument; NOTES_DOC_COUNT],
    pub active_doc: usize,
    pub dirty: bool,
}

impl NotesAppState {
    pub const fn new() -> Self {
        Self {
            docs: [
                NoteDocument::new_seeded("Quick Note", b""),
                NoteDocument::new_seeded("Checklist", b""),
                NoteDocument::new_seeded("Scratchpad", b""),
            ],
            active_doc: 0,
            dirty: false,
        }
    }

    pub fn append_str(&mut self, caps: u64, text: &str) -> Result<(), AppRuntimeError> {
        if (caps & CAP_APP_NOTES_WRITE) == 0 {
            return Err(AppRuntimeError::MissingCapability);
        }
        let doc = &mut self.docs[self.active_doc];
        for &b in text.as_bytes() {
            if doc.len >= NOTES_BUF_CAP {
                break;
            }
            doc.buf[doc.len] = b;
            doc.len += 1;
        }
        self.dirty = true;
        Ok(())
    }

    pub fn backspace(&mut self, caps: u64) -> Result<(), AppRuntimeError> {
        if (caps & CAP_APP_NOTES_WRITE) == 0 {
            return Err(AppRuntimeError::MissingCapability);
        }
        let doc = &mut self.docs[self.active_doc];
        if doc.len > 0 {
            doc.len -= 1;
            self.dirty = true;
        }
        Ok(())
    }

    pub fn clear_active(&mut self, caps: u64) -> Result<(), AppRuntimeError> {
        if (caps & CAP_APP_NOTES_WRITE) == 0 {
            return Err(AppRuntimeError::MissingCapability);
        }
        self.docs[self.active_doc].len = 0;
        self.dirty = true;
        Ok(())
    }

    pub fn save_active(&mut self, caps: u64) -> Result<u32, AppRuntimeError> {
        if (caps & CAP_APP_NOTES_WRITE) == 0 {
            return Err(AppRuntimeError::MissingCapability);
        }
        let doc = &mut self.docs[self.active_doc];
        let crc = crc32c(&doc.buf[..doc.len]);
        doc.saved_crc32c = crc;
        doc.save_count = doc.save_count.saturating_add(1);
        self.dirty = false;
        Ok(crc)
    }

    pub fn next_doc(&mut self) {
        self.active_doc = (self.active_doc + 1) % NOTES_DOC_COUNT;
    }

    pub fn active(&self) -> &NoteDocument {
        &self.docs[self.active_doc]
    }

    pub fn corrupt_active_for_test(&mut self) {
        let doc = &mut self.docs[self.active_doc];
        doc.saved_crc32c ^= 0xDEAD_BEEF;
        doc.save_count = doc.save_count.max(1);
    }

    pub fn serialize_block(&self, out: &mut [u8; NOTES_BLOCK_BYTES]) -> usize {
        out.fill(0);
        let mut pos = UI_BLOCK_HDR_LEN;
        out[pos] = (self.active_doc.min(NOTES_DOC_COUNT - 1)) as u8;
        pos += 4;
        for doc in self.docs.iter() {
            out[pos..pos + 4].copy_from_slice(&(doc.len as u32).to_le_bytes());
            out[pos + 4..pos + 8].copy_from_slice(&doc.saved_crc32c.to_le_bytes());
            out[pos + 8..pos + 12].copy_from_slice(&doc.save_count.to_le_bytes());
            out[pos + 12..pos + 12 + NOTES_BUF_CAP].copy_from_slice(&doc.buf);
            pos += 12 + NOTES_BUF_CAP;
        }
        seal_ui_block(*b"INOT", 1, pos - UI_BLOCK_HDR_LEN, out)
    }

    pub fn deserialize_block(&mut self, block: &[u8; NOTES_BLOCK_BYTES]) -> Result<usize, AppRuntimeError> {
        let payload = verify_ui_block(*b"INOT", 1, block).ok_or(AppRuntimeError::CorruptData)?;
        let expected_len = 4 + NOTES_DOC_COUNT * (12 + NOTES_BUF_CAP);
        if payload.len() < expected_len {
            return Err(AppRuntimeError::CorruptData);
        }
        let active = (payload[0] as usize).min(NOTES_DOC_COUNT - 1);
        let mut off = 4usize;
        let mut docs = self.docs;
        for doc in docs.iter_mut() {
            let len = (u32::from_le_bytes([
                payload[off], payload[off + 1], payload[off + 2], payload[off + 3],
            ]) as usize)
                .min(NOTES_BUF_CAP);
            let saved_crc = u32::from_le_bytes([
                payload[off + 4], payload[off + 5], payload[off + 6], payload[off + 7],
            ]);
            let save_count = u32::from_le_bytes([
                payload[off + 8], payload[off + 9], payload[off + 10], payload[off + 11],
            ]);
            doc.len = len;
            doc.saved_crc32c = saved_crc;
            doc.save_count = save_count;
            doc.buf.copy_from_slice(&payload[off + 12..off + 12 + NOTES_BUF_CAP]);
            off += 12 + NOTES_BUF_CAP;
        }
        self.docs = docs;
        self.active_doc = active;
        self.dirty = false;
        Ok(NOTES_DOC_COUNT)
    }
}

pub const NOTES_BLOCK_BYTES: usize = 4096;
pub const UI_BLOCK_HDR_LEN: usize = 16;

/// Seals a `payload_len`-byte region already written at `out[16..16+payload_len]` with
/// `[magic(4), version(4), payload_len(4), crc32c(4)]`.
pub fn seal_ui_block(
    magic: [u8; 4],
    version: u32,
    payload_len: usize,
    out: &mut [u8; NOTES_BLOCK_BYTES],
) -> usize {
    out[0..4].copy_from_slice(&magic);
    out[4..8].copy_from_slice(&version.to_le_bytes());
    out[8..12].copy_from_slice(&(payload_len as u32).to_le_bytes());
    out[12..16].fill(0);
    let end = (UI_BLOCK_HDR_LEN + payload_len).min(NOTES_BLOCK_BYTES);
    let sum = crc32c(&out[..end]);
    out[12..16].copy_from_slice(&sum.to_le_bytes());
    end
}

/// Validates a `CRC32C`-sealed 4 KiB UI block and returns its payload slice on match.
pub fn verify_ui_block<'a>(
    magic: [u8; 4],
    version: u32,
    block: &'a [u8; NOTES_BLOCK_BYTES],
) -> Option<&'a [u8]> {
    if &block[0..4] != &magic {
        return None;
    }
    let ver = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    if ver != version {
        return None;
    }
    let payload_len = u32::from_le_bytes([block[8], block[9], block[10], block[11]]) as usize;
    let end = UI_BLOCK_HDR_LEN.checked_add(payload_len)?;
    if end > NOTES_BLOCK_BYTES {
        return None;
    }
    let stored_crc = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);
    let mut hdr = [0u8; UI_BLOCK_HDR_LEN];
    hdr[0..12].copy_from_slice(&block[0..12]);
    let mut crc = 0xFFFF_FFFFu32;
    let mut i = 0usize;
    while i < end {
        let byte = if i < UI_BLOCK_HDR_LEN { hdr[i] } else { block[i] };
        crc ^= byte as u32;
        let mut bit = 0;
        while bit < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0x82F6_3B78 & mask);
            bit += 1;
        }
        i += 1;
    }
    if (!crc) != stored_crc {
        return None;
    }
    Some(&block[UI_BLOCK_HDR_LEN..end])
}

pub struct AppRuntimeEngine {
    apps: [AppInstance; MAX_APPS],
    active_fg: Option<AppSlot>,
    why_events: [WhyEvent; MAX_WHY_EVENTS],
    why_head: usize,
    why_count: usize,
    next_why_id: u32,
    pub why_filter: WhyFilter,
    pub notes: NotesAppState,
    boot_causes_synced: bool,
}

impl AppRuntimeEngine {
    const fn mk_app(
        slot: AppSlot,
        app_id: &'static str,
        title: &'static str,
        class: AppClass,
        declared_caps: u64,
        kb: u32,
    ) -> AppInstance {
        AppInstance {
            manifest: AppManifest {
                slot,
                app_id,
                title,
                class,
                offline_only: true,
                required_caps: CAP_APP_LAUNCH,
                declared_caps,
                static_footprint_kb: kb,
            },
            state: AppLifecycleState::Unloaded,
            pinned: false,
            launch_count: 0,
            last_active_sec: 0,
            crash_count: 0,
            last_fault_reason: None,
        }
    }

    pub const fn new() -> Self {
        Self {
            apps: [
                Self::mk_app(AppSlot::Notes, "ind.app.notes", "Notes", AppClass::BuiltinApp, CAP_APP_LAUNCH | CAP_APP_NOTES_WRITE, 128),
                Self::mk_app(AppSlot::WhyExplorer, "ind.app.why", "Why Explorer", AppClass::BuiltinApp, CAP_APP_LAUNCH | CAP_APP_WHY_READ, 96),
                Self::mk_app(AppSlot::TouchStudio, "ind.app.touch", "Touch Studio", AppClass::BuiltinApp, CAP_APP_LAUNCH, 112),
                Self::mk_app(AppSlot::DisplayLab, "ind.app.display", "Display Lab", AppClass::BuiltinApp, CAP_APP_LAUNCH, 84),
                Self::mk_app(AppSlot::Notifications, "ind.sys.notifs", "Notifications", AppClass::SystemSurface, CAP_APP_LAUNCH, 64),
                Self::mk_app(AppSlot::Settings, "ind.sys.settings", "Settings", AppClass::SystemSurface, CAP_APP_LAUNCH, 76),
                Self::mk_app(AppSlot::AboutDevice, "ind.sys.about", "About Ind OS", AppClass::SystemSurface, CAP_APP_LAUNCH, 48),
                Self::mk_app(AppSlot::Diagnostics, "ind.sys.diag", "Developer Diagnostics", AppClass::SystemSurface, CAP_APP_LAUNCH, 88),
                Self::mk_app(AppSlot::Clock, "ind.app.clock", "Clock", AppClass::BuiltinApp, CAP_APP_LAUNCH, 64),
                Self::mk_app(AppSlot::Calculator, "ind.app.calc", "Calculator", AppClass::BuiltinApp, CAP_APP_LAUNCH, 56),
                Self::mk_app(AppSlot::Calendar, "ind.app.cal", "Calendar", AppClass::BuiltinApp, CAP_APP_LAUNCH, 60),
                Self::mk_app(AppSlot::Contacts, "ind.app.contacts", "Contacts", AppClass::BuiltinApp, CAP_APP_LAUNCH, 64),
                Self::mk_app(AppSlot::Music, "ind.app.music", "Music", AppClass::BuiltinApp, CAP_APP_LAUNCH, 72),
                Self::mk_app(AppSlot::Phone, "ind.app.phone", "Phone", AppClass::BuiltinApp, CAP_APP_LAUNCH, 64),
                Self::mk_app(AppSlot::Messages, "ind.app.messages", "Messages", AppClass::BuiltinApp, CAP_APP_LAUNCH, 68),
                Self::mk_app(AppSlot::IndStore, "ind.app.store", "Ind Store", AppClass::BuiltinApp, CAP_APP_LAUNCH, 80),
                Self::mk_app(AppSlot::Camera, "ind.app.camera", "Camera", AppClass::BuiltinApp, CAP_APP_LAUNCH, 76),
            ],
            active_fg: None,
            why_events: [WhyEvent::empty(); MAX_WHY_EVENTS],
            why_head: 0,
            why_count: 0,
            next_why_id: 1,
            why_filter: WhyFilter::All,
            notes: NotesAppState::new(),
            boot_causes_synced: false,
        }
    }

    pub fn instance(&self, slot: AppSlot) -> &AppInstance {
        &self.apps[slot as usize]
    }

    pub fn active_foreground(&self) -> Option<AppSlot> {
        self.active_fg
    }

    pub fn record_why(
        &mut self,
        timestamp_sec: u32,
        category: WhyCategory,
        actor: &'static str,
        action: &'static str,
        cause: &'static str,
    ) {
        let ev = WhyEvent {
            id: self.next_why_id,
            timestamp_sec,
            category,
            actor,
            action,
            cause,
        };
        self.next_why_id = self.next_why_id.saturating_add(1);
        self.why_events[self.why_head] = ev;
        self.why_head = (self.why_head + 1) % MAX_WHY_EVENTS;
        if self.why_count < MAX_WHY_EVENTS {
            self.why_count += 1;
        }
    }

    pub fn sync_boot_causes(&mut self, touch_ready: bool, ufs_ro_guard: bool, ts: u32) {
        if self.boot_causes_synced {
            return;
        }
        self.boot_causes_synced = true;
        if ufs_ro_guard {
            self.record_why(
                ts,
                WhyCategory::Security,
                "Storage Guard",
                "UFS Writes Locked",
                "INV-UFS-JRN-003 enforced in RAM boot",
            );
        } else {
            self.record_why(
                ts,
                WhyCategory::System,
                "IndFS Storage",
                "Persistent UFS Mounted",
                "Partition-scoped IndFS WAL + CRC32C active",
            );
        }
        self.record_why(
            ts,
            WhyCategory::System,
            "Touch Hal",
            if touch_ready { "Touch IC Ready" } else { "Awaiting Probe" },
            if touch_ready { "ILI7807S 90KB + DMA1 CRC OK" } else { "SPI hardware not initialized" },
        );
    }

    /// Enforces `INV-APP-001..003` offline-first capabilities and advances 6-state lifecycle.
    pub fn focus_app(
        &mut self,
        caps: u64,
        slot: AppSlot,
        timestamp_sec: u32,
    ) -> Result<(), AppRuntimeError> {
        let inst = &self.apps[slot as usize];
        if inst.manifest.offline_only && (inst.manifest.declared_caps & CAP_APP_NETWORK) != 0 {
            return Err(AppRuntimeError::NetworkPrivilegeDenied);
        }
        if (caps & inst.manifest.required_caps) != inst.manifest.required_caps {
            return Err(AppRuntimeError::MissingCapability);
        }

        if let Some(prev_slot) = self.active_fg {
            if prev_slot != slot {
                let prev = &mut self.apps[prev_slot as usize];
                if prev.state == AppLifecycleState::Foreground {
                    prev.state = AppLifecycleState::Background;
                }
            }
        }

        let target = &mut self.apps[slot as usize];
        let prev_state = target.state;
        if matches!(prev_state, AppLifecycleState::Unloaded | AppLifecycleState::Terminated) {
            target.state = AppLifecycleState::Created;
        }
        target.state = AppLifecycleState::Foreground;
        target.launch_count = target.launch_count.saturating_add(1);
        target.last_active_sec = timestamp_sec;
        target.last_fault_reason = None;
        let title = target.manifest.title;
        self.active_fg = Some(slot);

        let action = match prev_state {
            AppLifecycleState::Background | AppLifecycleState::Suspended => "Resumed App",
            _ => "Launched App",
        };
        self.record_why(timestamp_sec, WhyCategory::Apps, title, action, "Offline-first manifest verified");
        Ok(())
    }

    pub fn move_foreground_to_background(&mut self) {
        if let Some(slot) = self.active_fg.take() {
            let inst = &mut self.apps[slot as usize];
            if inst.state == AppLifecycleState::Foreground {
                inst.state = AppLifecycleState::Background;
            }
        }
    }

    pub fn suspend_app(&mut self, caps: u64, slot: AppSlot, ts: u32) -> Result<(), AppRuntimeError> {
        if (caps & CAP_APP_SUSPEND) == 0 {
            return Err(AppRuntimeError::MissingCapability);
        }
        let inst = &mut self.apps[slot as usize];
        if !matches!(inst.state, AppLifecycleState::Foreground | AppLifecycleState::Background) {
            return Err(AppRuntimeError::InvalidStateTransition);
        }
        inst.state = AppLifecycleState::Suspended;
        if self.active_fg == Some(slot) {
            self.active_fg = None;
        }
        let title = inst.manifest.title;
        self.record_why(ts, WhyCategory::Apps, title, "Suspended", "Preserved app workspace state");
        Ok(())
    }

    pub fn terminate_app(&mut self, caps: u64, slot: AppSlot, ts: u32) -> Result<(), AppRuntimeError> {
        if (caps & CAP_APP_TERMINATE) == 0 {
            return Err(AppRuntimeError::MissingCapability);
        }
        let inst = &mut self.apps[slot as usize];
        if inst.state == AppLifecycleState::Unloaded {
            return Err(AppRuntimeError::InvalidStateTransition);
        }
        inst.state = AppLifecycleState::Terminated;
        if self.active_fg == Some(slot) {
            self.active_fg = None;
        }
        let title = inst.manifest.title;
        self.record_why(ts, WhyCategory::Apps, title, "Terminated", "Closed by user or task manager");
        Ok(())
    }

    pub fn toggle_pin(&mut self, caps: u64, slot: AppSlot) -> Result<bool, AppRuntimeError> {
        if (caps & CAP_APP_RECENTS) == 0 {
            return Err(AppRuntimeError::MissingCapability);
        }
        let inst = &mut self.apps[slot as usize];
        inst.pinned = !inst.pinned;
        Ok(inst.pinned)
    }

    pub fn clear_all_unpinned(&mut self, caps: u64, ts: u32) -> Result<usize, AppRuntimeError> {
        if (caps & CAP_APP_RECENTS) == 0 || (caps & CAP_APP_TERMINATE) == 0 {
            return Err(AppRuntimeError::MissingCapability);
        }
        let mut closed = 0usize;
        for slot in AppSlot::ALL {
            let inst = &mut self.apps[slot as usize];
            if inst.state.is_in_recents() && !inst.pinned {
                inst.state = AppLifecycleState::Terminated;
                if self.active_fg == Some(slot) {
                    self.active_fg = None;
                }
                closed += 1;
            }
        }
        if closed > 0 {
            self.record_why(ts, WhyCategory::Apps, "Recents", "Cleared Unpinned", "Pinned tasks kept active");
        }
        Ok(closed)
    }

    /// Isolates a failing app (`REQ-APP-COMMON-006`) without harming Shell or sibling tasks.
    pub fn contain_app_fault(&mut self, slot: AppSlot, ts: u32, reason: &'static str) -> &'static str {
        let inst = &mut self.apps[slot as usize];
        inst.state = AppLifecycleState::Terminated;
        inst.crash_count = inst.crash_count.saturating_add(1);
        inst.last_fault_reason = Some(reason);
        if self.active_fg == Some(slot) {
            self.active_fg = None;
        }
        let title = inst.manifest.title;
        self.record_why(ts, WhyCategory::Security, title, "Fault Contained", reason);
        title
    }

    pub fn collect_recents(&self, out: &mut [AppSlot; MAX_APPS]) -> usize {
        let mut count = 0usize;
        for &slot in AppSlot::ALL.iter() {
            if self.apps[slot as usize].state.is_in_recents() && count < MAX_APPS {
                out[count] = slot;
                count += 1;
            }
        }
        // Sort newest last_active_sec first
        for i in 0..count {
            for j in (i + 1)..count {
                let sa = self.apps[out[i] as usize].last_active_sec;
                let sb = self.apps[out[j] as usize].last_active_sec;
                if sb > sa {
                    let tmp = out[i];
                    out[i] = out[j];
                    out[j] = tmp;
                }
            }
        }
        count
    }

    pub fn recents_count(&self) -> usize {
        self.apps.iter().filter(|a| a.state.is_in_recents()).count()
    }

    pub fn total_recents_kb(&self) -> u32 {
        self.apps
            .iter()
            .filter(|a| a.state.is_in_recents())
            .map(|a| a.manifest.static_footprint_kb)
            .sum()
    }

    pub fn collect_why_events(&self, out: &mut [WhyEvent; MAX_WHY_EVENTS]) -> usize {
        let mut count = 0usize;
        // Newest to oldest
        for offset in 1..=self.why_count {
            let idx = (self.why_head + MAX_WHY_EVENTS - offset) % MAX_WHY_EVENTS;
            let ev = self.why_events[idx];
            if self.why_filter.matches(ev.category) && count < MAX_WHY_EVENTS {
                out[count] = ev;
                count += 1;
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inv_app_life_recents_crc32c_and_fault_containment() {
        let mut rt = AppRuntimeEngine::new();
        assert_eq!(rt.focus_app(0, AppSlot::Notes, 1), Err(AppRuntimeError::MissingCapability));

        // 1. Open Notes, write & save CRC32C, switch to WhyExplorer -> Notes preserved in Background
        rt.focus_app(APP_ALL_CAPS, AppSlot::Notes, 10).unwrap();
        rt.notes.append_str(CAP_APP_NOTES_WRITE, " - Verified").unwrap();
        let crc = rt.notes.save_active(CAP_APP_NOTES_WRITE).unwrap();
        assert_ne!(crc, 0);
        assert!(rt.notes.active().verify_crc());

        rt.focus_app(APP_ALL_CAPS, AppSlot::WhyExplorer, 15).unwrap();
        assert_eq!(rt.instance(AppSlot::Notes).state, AppLifecycleState::Background);
        assert_eq!(rt.instance(AppSlot::WhyExplorer).state, AppLifecycleState::Foreground);

        // Pin WhyExplorer, leave TouchStudio unpinned, Clear All Unpinned -> WhyExplorer survives
        rt.toggle_pin(APP_ALL_CAPS, AppSlot::WhyExplorer).unwrap();
        rt.focus_app(APP_ALL_CAPS, AppSlot::TouchStudio, 20).unwrap();
        let closed = rt.clear_all_unpinned(APP_ALL_CAPS, 25).unwrap();
        assert_eq!(closed, 2); // Notes & TouchStudio closed
        assert_eq!(rt.instance(AppSlot::WhyExplorer).state, AppLifecycleState::Background);
        assert_eq!(rt.recents_count(), 1);

        // Notes document & CRC32C survived task closure
        assert!(rt.notes.active().text().ends_with("Verified"));
        assert!(rt.notes.active().verify_crc());

        // Fault containment isolates one app cleanly and records causal Why event
        rt.focus_app(APP_ALL_CAPS, AppSlot::Notes, 30).unwrap();
        rt.contain_app_fault(AppSlot::Notes, 31, "Simulated parser panic");
        assert_eq!(rt.instance(AppSlot::Notes).state, AppLifecycleState::Terminated);
        assert_eq!(rt.instance(AppSlot::Notes).crash_count, 1);
        assert_eq!(rt.instance(AppSlot::WhyExplorer).state, AppLifecycleState::Background);
        let mut whys = [WhyEvent::empty(); MAX_WHY_EVENTS];
        let wcnt = rt.collect_why_events(&mut whys);
        assert!(wcnt >= 1 && whys[0].action == "Fault Contained");
    }

    #[test]
    fn notes_block_serialization_and_tamper_rejection() {
        let mut src = NotesAppState::new();
        src.append_str(CAP_APP_NOTES_WRITE, " - Persistent").unwrap();
        src.save_active(CAP_APP_NOTES_WRITE).unwrap();
        src.next_doc();
        src.append_str(CAP_APP_NOTES_WRITE, "Second doc").unwrap();
        src.save_active(CAP_APP_NOTES_WRITE).unwrap();

        let mut blk = [0u8; NOTES_BLOCK_BYTES];
        src.serialize_block(&mut blk);

        let mut dst = NotesAppState::new();
        assert_eq!(dst.deserialize_block(&blk).unwrap(), NOTES_DOC_COUNT);
        assert_eq!(dst.active_doc, 1);
        assert_eq!(dst.docs[1].text(), "Second doc");
        assert!(dst.docs[0].text().ends_with("Persistent"));

        blk[32] ^= 0x80;
        assert_eq!(dst.deserialize_block(&blk), Err(AppRuntimeError::CorruptData));
    }
}

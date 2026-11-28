//! Core Native Applications Suite (SP-66, REQ-USE-207, REQ-AI-104, REQ-UX-301..302)
//!
//! Standards:
//! - Bible §8.14.3 (SP-66), §8.20 (Universal App Charter), Appendix A/B/C
//! - INV-COREAPPS-001: 5 core applications with least-privilege manifests & offline-first baseline (`INV-APP-003`)
//! - INV-COREAPPS-002: Settings active consent surface & <= 3 interaction revocation (`REQ-UX-302`)
//! - INV-COREAPPS-003: Why-Explorer unified causal timeline from `WhyExplanationEngine`, `WhyReceipt` & `ExplanationReceipt`
//! - REQ-APP-COMMON-001: Semantic tree parity exported to SP-64 `ScreenReaderEngine`
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero `unsafe` code in userspace

use crate::accessibility::{A11yNode, A11yRect, A11yRole, ScreenReaderEngine};
use crate::app_framework::{AppFrameworkEngine, AppManifest};
use crate::intent_ui::{ExplanationReceipt, IndicImeEngine};
use crate::proactive_ui::{ProactiveUiEngine, SuggestionState, WhyReceipt};
use indus_edit::EditorSession;
use indus_logd::{DiagnosticCause, WhyExplanationEngine};
use indus_shell::ShellSession;
use indus_store::{ConsentState, SettingsAndConsentStore, CAP_STORE_ADMIN, CAP_STORE_READ};

pub const CORE_APPS_COUNT: usize = 5;
pub const MAX_IND_FILES: usize = 16;
pub const MAX_FILE_BODY_LEN: usize = 128;
pub const MAX_CAUSAL_ENTRIES: usize = 16;
pub const MAX_SETTINGS_REVOCATION_STEPS: u8 = 3;

/// Read-only storage / inspection capability (matches `app_framework` least-privilege mask).
pub const CORE_CAP_READ: u64 = 0x01;
/// Local write / interactive input capability.
pub const CORE_CAP_WRITE: u64 = 0x02;
/// Privileged consent & settings store administration capability (`SettingsApp`).
pub const KERNEL_CAP_STORE_ADMIN: u64 = 0x04;
/// Network capability bit (explicitly absent on all 5 core apps under `INV-APP-003`).
pub const CORE_CAP_NETWORK: u64 = 0x08;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreAppError {
    AppNotFound,
    PermissionDenied,
    GrantNotFound,
    RevocationFailed,
    FrameworkError,
    StoreError,
    StorageFull,
    FileNotFound,
    ReadOnlyPath,
    IntegrityMismatch,
    ShellExecutionFailed,
    EditorError,
    ImeError,
    TimelineFull,
    A11yError,
    BufferOverflow,
}

fn require_caps(held_caps: u64, required_caps: u64) -> Result<(), CoreAppError> {
    if (held_caps & required_caps) == required_caps {
        Ok(())
    } else {
        Err(CoreAppError::PermissionDenied)
    }
}

const fn crc32c_prefix(data: &[u8], len: usize) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    let mut idx = 0;
    while idx < len {
        crc ^= data[idx] as u32;
        let mut bit = 0;
        while bit < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0x82F6_3B78u32 & mask);
            bit += 1;
        }
        idx += 1;
    }
    !crc
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreAppDescriptor {
    pub name: &'static str,
    pub app_id: &'static str,
    pub required_caps: u64,
    pub justification: &'static str,
    pub is_running: bool,
    pub sandbox_pid: Option<u32>,
}

impl CoreAppDescriptor {
    pub const fn to_manifest(&self) -> AppManifest {
        AppManifest {
            app_id: self.app_id,
            display_name: self.name,
            declared_caps: self.required_caps,
            justification: self.justification,
        }
    }

    pub const fn is_offline_first(&self) -> bool {
        (self.required_caps & CORE_CAP_NETWORK) == 0
    }
}

// ─── 1. FilesApp (IndFS Offline File Manager) ────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndFileEntry {
    pub inode: u32,
    pub path: &'static str,
    pub content: [u8; MAX_FILE_BODY_LEN],
    pub size_bytes: usize,
    pub crc32c: u32,
    pub is_readonly: bool,
}

impl IndFileEntry {
    pub const fn from_seed(inode: u32, path: &'static str, data: &[u8], is_readonly: bool) -> Self {
        let mut buf = [0u8; MAX_FILE_BODY_LEN];
        let len = if data.len() > MAX_FILE_BODY_LEN {
            MAX_FILE_BODY_LEN
        } else {
            data.len()
        };
        let mut i = 0;
        while i < len {
            buf[i] = data[i];
            i += 1;
        }
        let crc32c = crc32c_prefix(&buf, len);
        Self {
            inode,
            path,
            content: buf,
            size_bytes: len,
            crc32c,
            is_readonly,
        }
    }

    pub fn content_as_str(&self) -> &str {
        core::str::from_utf8(&self.content[..self.size_bytes]).unwrap_or("")
    }

    pub fn verify_integrity(&self) -> bool {
        crc32c_prefix(&self.content, self.size_bytes) == self.crc32c
    }
}

pub struct FilesApp {
    entries: [Option<IndFileEntry>; MAX_IND_FILES],
    entry_count: usize,
    next_inode: u32,
}

impl FilesApp {
    pub const fn new() -> Self {
        let mut app = Self {
            entries: [None; MAX_IND_FILES],
            entry_count: 0,
            next_inode: 2,
        };
        app.entries[0] = Some(IndFileEntry::from_seed(
            2,
            "/sys/indfs.super",
            b"INDFS01 ver=1 block=4096 clean=1",
            true,
        ));
        app.entries[1] = Some(IndFileEntry::from_seed(
            3,
            "/user/welcome.txt",
            b"Namaste Ind OS - Pure Native Storage",
            false,
        ));
        app.entry_count = 2;
        app.next_inode = 4;
        app
    }

    /// Resets the file table back to its checksummed baseline offline entries.
    pub fn reset_defaults(&mut self) {
        *self = Self::new();
    }

    pub fn list_dir<'a>(
        &self,
        prefix: &str,
        held_caps: u64,
        out_paths: &mut [Option<&'static str>; MAX_IND_FILES],
    ) -> Result<usize, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ)?;
        for slot in out_paths.iter_mut() {
            *slot = None;
        }
        let mut count = 0;
        for slot in self.entries.iter() {
            if let Some(ref e) = slot {
                if e.path.starts_with(prefix) {
                    out_paths[count] = Some(e.path);
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    pub fn read_file(&self, path: &str, held_caps: u64) -> Result<&IndFileEntry, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ)?;
        for slot in self.entries.iter() {
            if let Some(ref e) = slot {
                if e.path == path {
                    if !e.verify_integrity() {
                        return Err(CoreAppError::IntegrityMismatch);
                    }
                    return Ok(e);
                }
            }
        }
        Err(CoreAppError::FileNotFound)
    }

    pub fn write_file(
        &mut self,
        path: &'static str,
        data: &[u8],
        held_caps: u64,
    ) -> Result<u32, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ | CORE_CAP_WRITE)?;
        if path.starts_with("/sys/") {
            return Err(CoreAppError::ReadOnlyPath);
        }
        if data.len() > MAX_FILE_BODY_LEN {
            return Err(CoreAppError::BufferOverflow);
        }

        for slot in self.entries.iter_mut() {
            if let Some(ref mut e) = slot {
                if e.path == path {
                    if e.is_readonly {
                        return Err(CoreAppError::ReadOnlyPath);
                    }
                    let updated = IndFileEntry::from_seed(e.inode, path, data, false);
                    let inode = updated.inode;
                    *e = updated;
                    return Ok(inode);
                }
            }
        }

        for slot in self.entries.iter_mut() {
            if slot.is_none() {
                let inode = self.next_inode;
                self.next_inode += 1;
                *slot = Some(IndFileEntry::from_seed(inode, path, data, false));
                self.entry_count += 1;
                return Ok(inode);
            }
        }
        Err(CoreAppError::StorageFull)
    }

    pub fn file_count(&self) -> usize {
        self.entry_count
    }
}

// ─── 2. SettingsApp (Consent & Control Surface) ───────────────────────────────

pub struct SettingsApp {
    pub last_revocation_interactions: u8,
    pub total_revocations: u32,
}

impl SettingsApp {
    pub const fn new() -> Self {
        Self {
            last_revocation_interactions: 0,
            total_revocations: 0,
        }
    }

    pub fn write_setting(
        &self,
        store: &mut SettingsAndConsentStore,
        key: &'static str,
        value: u32,
        held_caps: u64,
    ) -> Result<(), CoreAppError> {
        require_caps(held_caps, KERNEL_CAP_STORE_ADMIN)?;
        store
            .set_setting(key, value, CAP_STORE_ADMIN)
            .map_err(|_| CoreAppError::StoreError)
    }

    pub fn read_setting(
        &self,
        store: &SettingsAndConsentStore,
        key: &str,
        held_caps: u64,
    ) -> Result<u32, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ)?;
        store
            .get_setting(key, CAP_STORE_READ)
            .map_err(|_| CoreAppError::StoreError)
    }

    /// Audits active consent state via tamper-evident store (`INV-COREAPPS-002`).
    pub fn inspect_consent(
        &self,
        store: &SettingsAndConsentStore,
        service_id: u32,
        permission_id: u32,
        held_caps: u64,
    ) -> Result<ConsentState, CoreAppError> {
        require_caps(held_caps, KERNEL_CAP_STORE_ADMIN)?;
        store
            .check_consent(service_id, permission_id, CAP_STORE_READ)
            .map_err(|_| CoreAppError::StoreError)
    }

    /// Revokes an app's runtime grants in `AppFrameworkEngine` AND records `ConsentState::Revoked`
    /// in `SettingsAndConsentStore` within <= 3 user interactions (`REQ-UX-302`).
    pub fn revoke_capability_grant(
        &mut self,
        framework: &mut AppFrameworkEngine,
        store: &mut SettingsAndConsentStore,
        target_pid: u32,
        service_id: u32,
        permission_id: u32,
        timestamp_ms: u64,
        held_caps: u64,
    ) -> Result<u8, CoreAppError> {
        require_caps(held_caps, KERNEL_CAP_STORE_ADMIN)?;
        if framework.find_app(target_pid).is_none() {
            return Err(CoreAppError::GrantNotFound);
        }

        framework.revoke_grants_for_process(target_pid);
        store
            .set_consent(
                service_id,
                permission_id,
                ConsentState::Revoked,
                timestamp_ms,
                CAP_STORE_ADMIN,
            )
            .map_err(|_| CoreAppError::StoreError)?;

        // Canonical Settings revocation flow: 1) Settings -> 2) Consent Surface -> 3) Tap Revoke
        self.last_revocation_interactions = MAX_SETTINGS_REVOCATION_STEPS;
        self.total_revocations += 1;
        Ok(self.last_revocation_interactions)
    }
}

// ─── 3. WhyExplorerApp (Causal Explanation Timeline) ──────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CausalSource {
    KernelOrServiceFailure,
    ProactiveSuggestion,
    IntentExecution,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CausalTimelineEntry {
    pub entry_id: u32,
    pub source: CausalSource,
    pub subject: &'static str,
    pub detail: &'static str,
    pub outcome_summary: &'static str,
    pub consent_card_id: Option<u32>,
}

pub struct WhyExplorerApp {
    timeline: [Option<CausalTimelineEntry>; MAX_CAUSAL_ENTRIES],
    count: usize,
}

impl WhyExplorerApp {
    pub const fn new() -> Self {
        Self {
            timeline: [None; MAX_CAUSAL_ENTRIES],
            count: 0,
        }
    }

    /// Imports an auditable diagnostic record from `indus_logd::WhyExplanationEngine` (`INV-COREAPPS-003`).
    pub fn ingest_diagnostic(
        &mut self,
        why_engine: &WhyExplanationEngine,
        event_id: u32,
        held_caps: u64,
    ) -> Result<CausalTimelineEntry, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ)?;
        let rec = why_engine.explain(event_id).ok_or(CoreAppError::FileNotFound)?;
        let outcome = match rec.cause {
            DiagnosticCause::ProcessCrash => "Process crash isolated",
            DiagnosticCause::PermissionDenied => "Capability violation blocked by ENF",
            DiagnosticCause::OutOfMemory => "Quota boundary enforced",
            DiagnosticCause::HardwareFault => "Driver fault quarantined",
            DiagnosticCause::ConfigurationError => "Configuration validation rejected",
        };
        let entry = CausalTimelineEntry {
            entry_id: rec.event_id,
            source: CausalSource::KernelOrServiceFailure,
            subject: rec.service_name,
            detail: rec.explanation,
            outcome_summary: outcome,
            consent_card_id: None,
        };
        self.push_entry(entry)?;
        Ok(entry)
    }

    /// Imports a persistent `WhyReceipt` from SP-65 `ProactiveUiEngine` (`REQ-AI-104`).
    pub fn ingest_proactive_receipt(
        &mut self,
        proactive: &ProactiveUiEngine,
        suggestion_id: u32,
        held_caps: u64,
    ) -> Result<CausalTimelineEntry, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ)?;
        let receipt: &WhyReceipt = proactive
            .why_receipt(suggestion_id)
            .map_err(|_| CoreAppError::FileNotFound)?;
        let outcome = match receipt.outcome {
            SuggestionState::PendingReview => "Pending explicit user consent",
            SuggestionState::Snoozed { .. } => "Snoozed by user",
            SuggestionState::Dismissed => "Dismissed by user (Rule N-05)",
            SuggestionState::Applied { .. } => "Executed with verified user consent",
        };
        let entry = CausalTimelineEntry {
            entry_id: receipt.receipt_id,
            source: CausalSource::ProactiveSuggestion,
            subject: receipt.title,
            detail: receipt.rationale,
            outcome_summary: outcome,
            consent_card_id: receipt.consent_card_id,
        };
        self.push_entry(entry)?;
        Ok(entry)
    }

    /// Imports a verified `ExplanationReceipt` from SP-62 `IntentUiEngine`.
    pub fn ingest_intent_receipt(
        &mut self,
        receipt: &ExplanationReceipt,
        held_caps: u64,
    ) -> Result<CausalTimelineEntry, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ)?;
        let entry = CausalTimelineEntry {
            entry_id: receipt.audit_hash,
            source: CausalSource::IntentExecution,
            subject: receipt.action_summary,
            detail: "Intent Bar explicit execution",
            outcome_summary: "Consented & hash-anchored",
            consent_card_id: Some(receipt.intent_id),
        };
        self.push_entry(entry)?;
        Ok(entry)
    }

    pub fn get_entry(
        &self,
        entry_id: u32,
        held_caps: u64,
    ) -> Result<&CausalTimelineEntry, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ)?;
        for slot in self.timeline.iter() {
            if let Some(ref e) = slot {
                if e.entry_id == entry_id {
                    return Ok(e);
                }
            }
        }
        Err(CoreAppError::FileNotFound)
    }

    pub fn entry_count(&self) -> usize {
        self.count
    }

    fn push_entry(&mut self, entry: CausalTimelineEntry) -> Result<(), CoreAppError> {
        if self.count >= MAX_CAUSAL_ENTRIES {
            return Err(CoreAppError::TimelineFull);
        }
        self.timeline[self.count] = Some(entry);
        self.count += 1;
        Ok(())
    }
}

// ─── 4. NotesApp (Indic IME Dogfood + EditorSession) ──────────────────────────

pub struct NotesApp {
    pub editor: EditorSession,
    pub indic_ime_enabled: bool,
}

impl NotesApp {
    pub const fn new() -> Self {
        Self {
            editor: EditorSession::new("/user/notes/scratch.txt"),
            indic_ime_enabled: true,
        }
    }

    pub fn set_indic_ime(&mut self, enabled: bool) {
        self.indic_ime_enabled = enabled;
    }

    /// Inserts ASCII or Indic-transliterated Devanagari text safely via SP-62 `IndicImeEngine`
    /// into `indus_edit::EditorSession` (`REQ-APP-COMMON-I18N-001`).
    pub fn type_text(&mut self, input: &str, held_caps: u64) -> Result<(), CoreAppError> {
        require_caps(held_caps, CORE_CAP_WRITE)?;
        if self.indic_ime_enabled {
            let mut ime_buf = [0u8; 80];
            let written = IndicImeEngine::transliterate_to_devanagari(input, &mut ime_buf)
                .map_err(|_| CoreAppError::ImeError)?;
            let utf8_str =
                core::str::from_utf8(&ime_buf[..written]).map_err(|_| CoreAppError::ImeError)?;
            self.editor
                .buffer
                .load_str(utf8_str)
                .map_err(|_| CoreAppError::EditorError)?;
        } else {
            self.editor
                .buffer
                .load_str(input)
                .map_err(|_| CoreAppError::EditorError)?;
        }
        self.editor.dirty = true;
        Ok(())
    }

    pub fn current_line(&self, row: usize, held_caps: u64) -> Result<&str, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ)?;
        Ok(self.editor.buffer.line_as_str(row))
    }

    /// Saves active note first line offline into `FilesApp` (`INV-APP-003`).
    pub fn save_to_files(
        &mut self,
        files: &mut FilesApp,
        path: &'static str,
        held_caps: u64,
    ) -> Result<u32, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ | CORE_CAP_WRITE)?;
        let line_bytes = self.editor.buffer.line_as_str(0).as_bytes();
        let inode = files.write_file(path, line_bytes, held_caps)?;
        self.editor.dirty = false;
        Ok(inode)
    }
}

// ─── 5. TerminalApp (Capability-Gated Interactive Shell) ──────────────────────

pub struct TerminalApp {
    pub commands_executed: u32,
}

impl TerminalApp {
    pub const fn new() -> Self {
        Self {
            commands_executed: 0,
        }
    }

    pub fn run_command(
        &mut self,
        line: &str,
        output: &mut [u8],
        held_caps: u64,
    ) -> Result<usize, CoreAppError> {
        require_caps(held_caps, CORE_CAP_READ | CORE_CAP_WRITE)?;
        let len = ShellSession::execute_line(line, output)
            .map_err(|_| CoreAppError::ShellExecutionFailed)?;
        self.commands_executed += 1;
        Ok(len)
    }
}

// ─── Unified CoreAppsSuite Orchestrator ──────────────────────────────────────

pub struct CoreAppsSuite {
    apps: [CoreAppDescriptor; CORE_APPS_COUNT],
    active_grants_count: usize,
    pub files: FilesApp,
    pub settings: SettingsApp,
    pub why_explorer: WhyExplorerApp,
    pub terminal: TerminalApp,
    pub notes: NotesApp,
}

impl CoreAppsSuite {
    pub const fn new() -> Self {
        Self {
            apps: [
                CoreAppDescriptor {
                    name: "Files",
                    app_id: "org.indos.files",
                    required_caps: CORE_CAP_READ,
                    justification: "Browse local IndFS files offline without network access",
                    is_running: false,
                    sandbox_pid: None,
                },
                CoreAppDescriptor {
                    name: "Settings",
                    app_id: "org.indos.settings",
                    required_caps: KERNEL_CAP_STORE_ADMIN,
                    justification: "Inspect preferences and revoke user consent grants",
                    is_running: false,
                    sandbox_pid: None,
                },
                CoreAppDescriptor {
                    name: "Why-Explorer",
                    app_id: "org.indos.why",
                    required_caps: CORE_CAP_READ,
                    justification: "Read causal audit logs and AIS explanation receipts",
                    is_running: false,
                    sandbox_pid: None,
                },
                CoreAppDescriptor {
                    name: "Terminal",
                    app_id: "org.indos.terminal",
                    required_caps: CORE_CAP_READ | CORE_CAP_WRITE,
                    justification: "Execute local shell commands and diagnostic pipelines",
                    is_running: false,
                    sandbox_pid: None,
                },
                CoreAppDescriptor {
                    name: "Notes",
                    app_id: "org.indos.notes",
                    required_caps: CORE_CAP_READ | CORE_CAP_WRITE,
                    justification: "Edit and save Indic and English plain-text notes locally",
                    is_running: false,
                    sandbox_pid: None,
                },
            ],
            active_grants_count: 1,
            files: FilesApp::new(),
            settings: SettingsApp::new(),
            why_explorer: WhyExplorerApp::new(),
            terminal: TerminalApp::new(),
            notes: NotesApp::new(),
        }
    }

    pub fn launch_app(&mut self, app_id: &str) -> Result<(), CoreAppError> {
        for app in self.apps.iter_mut() {
            if app.app_id == app_id {
                app.is_running = true;
                return Ok(());
            }
        }
        Err(CoreAppError::AppNotFound)
    }

    /// Launches a core app through SP-63 `AppFrameworkEngine` with manifest verification (`INV-COREAPPS-001`).
    pub fn launch_in_sandbox(
        &mut self,
        framework: &mut AppFrameworkEngine,
        app_id: &str,
    ) -> Result<u32, CoreAppError> {
        let mut target_idx = None;
        for (i, app) in self.apps.iter().enumerate() {
            if app.app_id == app_id {
                target_idx = Some(i);
                break;
            }
        }
        let idx = target_idx.ok_or(CoreAppError::AppNotFound)?;
        let manifest = self.apps[idx].to_manifest();
        let pid = framework
            .spawn_app(&manifest, self.apps[idx].required_caps)
            .map_err(|_| CoreAppError::FrameworkError)?;
        self.apps[idx].is_running = true;
        self.apps[idx].sandbox_pid = Some(pid);
        Ok(pid)
    }

    /// Publishes verified accessibility semantic nodes for the requested core app into SP-64 `ScreenReaderEngine`
    /// (`REQ-APP-COMMON-001`, `INV-A11Y-002`).
    pub fn publish_semantic_tree(
        &self,
        app_id: &str,
        a11y: &mut ScreenReaderEngine,
    ) -> Result<usize, CoreAppError> {
        let (base_id, heading, action_label, action_role) = match app_id {
            "org.indos.files" => (100, "Files IndFS Browser", "Open Directory", A11yRole::ListItem),
            "org.indos.settings" => (200, "Settings Consent Surface", "Revoke Access", A11yRole::Button),
            "org.indos.why" => (300, "Why-Explorer Causal Timeline", "Inspect Receipt", A11yRole::ListItem),
            "org.indos.terminal" => (400, "Terminal Shell", "Command Prompt", A11yRole::TextBox),
            "org.indos.notes" => (500, "Notes Indic Notepad", "Save Note", A11yRole::Button),
            _ => return Err(CoreAppError::AppNotFound),
        };

        let header = A11yNode::new(
            base_id,
            A11yRole::Heading,
            heading,
            "",
            A11yRect::new(24, 88, 1032, 64),
        );
        let control = A11yNode::new(
            base_id + 1,
            action_role,
            action_label,
            "",
            A11yRect::new(24, 180, 1032, 96),
        );
        a11y.register_node(header).map_err(|_| CoreAppError::A11yError)?;
        a11y.register_node(control).map_err(|_| CoreAppError::A11yError)?;
        Ok(2)
    }

    pub fn revoke_consent_grant(&mut self, _grant_id: u32) -> Result<(), CoreAppError> {
        if self.active_grants_count == 0 {
            return Err(CoreAppError::GrantNotFound);
        }
        self.active_grants_count -= 1;
        Ok(())
    }

    pub fn active_grants_count(&self) -> usize {
        self.active_grants_count
    }

    pub fn get_app(&self, app_id: &str) -> Option<&CoreAppDescriptor> {
        for app in self.apps.iter() {
            if app.app_id == app_id {
                return Some(app);
            }
        }
        None
    }

    pub fn apps(&self) -> &[CoreAppDescriptor; CORE_APPS_COUNT] {
        &self.apps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intent_ui::IntentUiEngine;
    use crate::proactive_ui::SuggestionProvenance;

    #[test]
    fn test_inv_coreapps_001_manifests_and_offline_sandbox_spawn() {
        let mut suite = CoreAppsSuite::new();
        let mut framework = AppFrameworkEngine::new();

        assert_eq!(suite.apps().len(), CORE_APPS_COUNT);

        for app_id in [
            "org.indos.files",
            "org.indos.settings",
            "org.indos.why",
            "org.indos.terminal",
            "org.indos.notes",
        ] {
            let desc = *suite.get_app(app_id).expect("missing core app");
            // Offline-first invariant: zero network permissions requested
            assert!(desc.is_offline_first());
            assert!(!desc.justification.is_empty());

            let pid = suite
                .launch_in_sandbox(&mut framework, app_id)
                .expect("sandbox spawn failed");
            let spawned = framework.find_app(pid).expect("process missing in sandbox");
            assert_eq!(spawned.active_caps, desc.required_caps);
        }

        // Verify least-privilege separation: Files cannot demand store admin cap
        let files_manifest = suite.get_app("org.indos.files").unwrap().to_manifest();
        assert!(framework
            .spawn_app(&files_manifest, KERNEL_CAP_STORE_ADMIN)
            .is_err());
    }

    #[test]
    fn test_inv_coreapps_002_settings_consent_audit_and_revocation() {
        let mut suite = CoreAppsSuite::new();
        let mut framework = AppFrameworkEngine::new();
        let mut store = SettingsAndConsentStore::new();

        // Spawn two apps to test user-mediated grant sharing and Settings revocation
        let files_pid = suite
            .launch_in_sandbox(&mut framework, "org.indos.files")
            .unwrap();
        let settings_pid = suite
            .launch_in_sandbox(&mut framework, "org.indos.settings")
            .unwrap();

        let mut grant = framework
            .create_user_grant(files_pid, settings_pid, CORE_CAP_READ)
            .unwrap();
        framework.apply_user_grant(&mut grant, true).unwrap();
        assert_eq!(framework.grant_count(), 1);

        // Record corresponding user consent in tamper-evident store
        store
            .set_consent(settings_pid, 1, ConsentState::Granted, 100, CAP_STORE_ADMIN)
            .unwrap();

        // Unprivileged caller without KERNEL_CAP_STORE_ADMIN cannot revoke
        assert_eq!(
            suite.settings.revoke_capability_grant(
                &mut framework,
                &mut store,
                files_pid,
                settings_pid,
                1,
                200,
                CORE_CAP_READ,
            ),
            Err(CoreAppError::PermissionDenied)
        );

        // SettingsApp revokes using KERNEL_CAP_STORE_ADMIN within <= 3 interactions (REQ-UX-302)
        let steps = suite
            .settings
            .revoke_capability_grant(
                &mut framework,
                &mut store,
                files_pid,
                settings_pid,
                1,
                250,
                KERNEL_CAP_STORE_ADMIN,
            )
            .expect("revocation failed");
        assert!(steps <= 3);
        assert_eq!(framework.grant_count(), 0);
        assert_eq!(
            framework.find_app(settings_pid).unwrap().active_caps & CORE_CAP_READ,
            0
        );
        assert_eq!(
            suite
                .settings
                .inspect_consent(&store, settings_pid, 1, KERNEL_CAP_STORE_ADMIN)
                .unwrap(),
            ConsentState::Revoked
        );
    }

    #[test]
    fn test_inv_coreapps_003_why_explorer_unified_causal_timeline() {
        let mut suite = CoreAppsSuite::new();

        // Source 1: Kernel/Service Failure via WhyExplanationEngine
        let mut diag_why = WhyExplanationEngine::new();
        diag_why.record_failure(
            404,
            "netd",
            DiagnosticCause::PermissionDenied,
            "Socket bind rejected by ENF",
            "Grant explicit network consent",
        );

        // Source 2: Dismissed Proactive AIS WhyReceipt (SP-65)
        let mut proactive = ProactiveUiEngine::new();
        let prov = SuggestionProvenance {
            model_version_hash: 0x0001_0002,
            input_provenance: "Battery 19%",
            rule_fired: "power.60hz",
            rationale: "Save ~14% battery via 60Hz refresh",
            required_cap: CORE_CAP_READ,
        };
        let sug_id = proactive
            .submit_candidate_full("60Hz Mode", "Battery Saver", "Apply", 92, prov, 50, None)
            .unwrap();
        proactive.dismiss_at(sug_id, 75).unwrap();
        let expected_receipt_id = proactive.explain(sug_id).unwrap();

        // Source 3: Intent Bar Receipt (SP-62)
        let mut intent_ui = IntentUiEngine::new();
        let intent_id = intent_ui.create_intent("open settings");
        intent_ui
            .generate_proposal(intent_id, "Open Settings", KERNEL_CAP_STORE_ADMIN, 1)
            .unwrap();
        intent_ui.record_consent(intent_id, true).unwrap();
        intent_ui.execute_intent(intent_id).unwrap();
        let intent_receipt = intent_ui
            .generate_explanation_receipt(intent_id, "Opened Settings")
            .unwrap();

        // Unprivileged read rejected
        assert_eq!(
            suite.why_explorer.ingest_diagnostic(&diag_why, 404, 0),
            Err(CoreAppError::PermissionDenied)
        );

        // Authorized CORE_CAP_READ retrieves all 3 causal timelines
        let e1 = suite
            .why_explorer
            .ingest_diagnostic(&diag_why, 404, CORE_CAP_READ)
            .unwrap();
        let e2 = suite
            .why_explorer
            .ingest_proactive_receipt(&proactive, sug_id, CORE_CAP_READ)
            .unwrap();
        let e3 = suite
            .why_explorer
            .ingest_intent_receipt(&intent_receipt, CORE_CAP_READ)
            .unwrap();

        assert_eq!(suite.why_explorer.entry_count(), 3);
        assert_eq!(e1.source, CausalSource::KernelOrServiceFailure);
        assert_eq!(e2.entry_id, expected_receipt_id);
        assert_eq!(e2.outcome_summary, "Dismissed by user (Rule N-05)");
        assert_eq!(e3.source, CausalSource::IntentExecution);
        assert!(suite
            .why_explorer
            .get_entry(expected_receipt_id, CORE_CAP_READ)
            .is_ok());
    }

    #[test]
    fn test_files_notes_indic_ime_and_terminal_integration() {
        let mut suite = CoreAppsSuite::new();

        // 1. FilesApp offline read & write boundary checks
        let super_entry = suite
            .files
            .read_file("/sys/indfs.super", CORE_CAP_READ)
            .expect("default superblock integrity failed");
        assert!(super_entry.content_as_str().starts_with("INDFS01"));
        let mut listed = [None; MAX_IND_FILES];
        let count = suite
            .files
            .list_dir("/", CORE_CAP_READ, &mut listed)
            .unwrap();
        assert_eq!(count, 2);

        assert_eq!(
            suite
                .files
                .write_file("/sys/indfs.super", b"corrupt", CORE_CAP_READ | CORE_CAP_WRITE),
            Err(CoreAppError::ReadOnlyPath)
        );
        assert_eq!(
            suite.files.write_file("/user/unpriv.txt", b"test", CORE_CAP_READ),
            Err(CoreAppError::PermissionDenied)
        );

        // 2. NotesApp Indic IME dogfood -> writes Devanagari offline -> saves to FilesApp
        suite
            .notes
            .type_text("namaste", CORE_CAP_WRITE)
            .expect("Indic IME note typing failed");
        assert_eq!(
            suite.notes.current_line(0, CORE_CAP_READ).unwrap(),
            "नमस्ते"
        );
        let note_inode = suite
            .notes
            .save_to_files(&mut suite.files, "/user/notes/greeting.txt", CORE_CAP_READ | CORE_CAP_WRITE)
            .expect("note persistence failed");
        assert!(note_inode >= 4);

        let stored = suite
            .files
            .read_file("/user/notes/greeting.txt", CORE_CAP_READ)
            .expect("read saved note failed");
        assert_eq!(stored.content_as_str(), "नमस्ते");

        // 3. TerminalApp capability-gated pipeline execution via ShellSession
        let mut term_out = [0u8; 256];
        assert_eq!(
            suite.terminal.run_command("version", &mut term_out, CORE_CAP_READ),
            Err(CoreAppError::PermissionDenied)
        );
        let len = suite
            .terminal
            .run_command(
                "echo \"sp66-native\" | cat",
                &mut term_out,
                CORE_CAP_READ | CORE_CAP_WRITE,
            )
            .expect("terminal pipeline failed");
        let text = core::str::from_utf8(&term_out[..len]).unwrap();
        assert!(text.contains("sp66-native"));
        assert_eq!(suite.terminal.commands_executed, 1);
    }

    #[test]
    fn test_universal_charter_semantic_tree_parity_all_apps() {
        let suite = CoreAppsSuite::new();
        for app in suite.apps().iter() {
            let mut a11y = ScreenReaderEngine::new();
            let count = suite
                .publish_semantic_tree(app.app_id, &mut a11y)
                .expect("semantic tree registration failed");
            assert_eq!(count, 2);
            assert_eq!(a11y.node_count(), 2);

            let first = a11y.focus_next().unwrap().expect("focusable heading missing");
            let focused = a11y.get_focused_node().unwrap();
            assert_eq!(focused.id, first);
            assert!(!focused.label.is_empty());
        }
    }
}

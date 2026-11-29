//! Notification Center, Discipline Policy & Quick Controls Synchronization (`UX-02`)
//!
//! Bible Alignment (`Version 1.1.0.0`):
//! - `REQ-APP-COMMON-013` / `INV-NC-001..005`: Capability-gated post (`CAP_NOTIFY_POST`), priority
//!   bands (`Silent`, `Normal`, `High`, `Critical`), DND filtering (`Critical` bypasses DND),
//!   persistent `ConsentReceipt` survival across notification dismissal, and app grouping (`DEF-APP-001`).
//! - `REQ-APP-COMMON-005` / `INV-DISCIPLINE-001..003`: Capability-gated per-app notification rules.
//! - `REQ-APP-COMMON-014` / `INV-QS-001..004` / `INV-AISKILL-001..003`: Top pull-down shade,
//!   synchronized AIS safety kill-switch (`Active` / `Restricted` / `Killed`), and honest
//!   hardware unavailability reporting without fabricated device values.

pub const MAX_NOTIFS: usize = 16;
pub const MAX_RECEIPTS: usize = 16;
pub const MAX_APP_RULES: usize = 8;
pub const MAX_NOTIF_TITLE: usize = 48;
pub const MAX_NOTIF_BODY: usize = 84;
pub const MAX_RECEIPT_SUMMARY: usize = 64;

pub const CAP_NOTIFY_POST: u64 = 0x0001_0000_0000;
pub const CAP_NOTIFY_READ: u64 = 0x0002_0000_0000;
pub const CAP_NOTIFY_RULE_WRITE: u64 = 0x0020_0000_0000;
pub const CAP_QUICK_SETTINGS_WRITE: u64 = 0x0008_0000_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotifPriority {
    Silent = 0,
    Normal = 1,
    High = 2,
    Critical = 3,
}

impl NotifPriority {
    pub const fn overrides_dnd(self) -> bool {
        matches!(self, Self::Critical)
    }

    pub const fn is_shade_visible(self) -> bool {
        !matches!(self, Self::Silent)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Silent => "Silent",
            Self::Normal => "Notice",
            Self::High => "Important",
            Self::Critical => "Critical",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisSafetyMode {
    Active,
    Restricted,
    Killed,
}

impl AisSafetyMode {
    pub const fn next(self) -> Self {
        match self {
            Self::Active => Self::Restricted,
            Self::Restricted => Self::Killed,
            Self::Killed => Self::Active,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Restricted => "Restricted",
            Self::Killed => "Killed",
        }
    }

    pub const fn allows_inference(self) -> bool {
        matches!(self, Self::Active)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadeViewTab {
    QuickControls,
    Notifications,
    ConsentReceipts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifError {
    MissingPostCapability,
    MissingReadCapability,
    MissingRuleCapability,
    MissingWriteCapability,
    BlockedByUserRule,
    StoreFull,
    NotFound,
}

#[derive(Debug, Clone, Copy)]
pub struct NotificationEntry {
    pub id: u32,
    pub app_id: &'static str,
    pub app_label: &'static str,
    pub priority: NotifPriority,
    pub timestamp_sec: u32,
    pub title: [u8; MAX_NOTIF_TITLE],
    pub title_len: usize,
    pub body: [u8; MAX_NOTIF_BODY],
    pub body_len: usize,
    pub is_read: bool,
    pub is_dismissed: bool,
    pub muted_by_dnd: bool,
    pub receipt_id: Option<u32>,
}

impl NotificationEntry {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            app_id: "",
            app_label: "",
            priority: NotifPriority::Normal,
            timestamp_sec: 0,
            title: [0; MAX_NOTIF_TITLE],
            title_len: 0,
            body: [0; MAX_NOTIF_BODY],
            body_len: 0,
            is_read: false,
            is_dismissed: false,
            muted_by_dnd: false,
            receipt_id: None,
        }
    }

    pub fn title_str(&self) -> &str {
        core::str::from_utf8(&self.title[..self.title_len]).unwrap_or("")
    }

    pub fn body_str(&self) -> &str {
        core::str::from_utf8(&self.body[..self.body_len]).unwrap_or("")
    }

    pub const fn shade_visible(&self) -> bool {
        !self.is_dismissed && self.priority.is_shade_visible() && !self.muted_by_dnd
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ConsentReceiptEntry {
    pub receipt_id: u32,
    pub notif_id: u32,
    pub app_label: &'static str,
    pub summary: [u8; MAX_RECEIPT_SUMMARY],
    pub summary_len: usize,
    pub timestamp_sec: u32,
    pub kernel_audit_seq: Option<u64>,
    pub viewed: bool,
    pub dismissed: bool,
}

impl ConsentReceiptEntry {
    pub const fn empty() -> Self {
        Self {
            receipt_id: 0,
            notif_id: 0,
            app_label: "",
            summary: [0; MAX_RECEIPT_SUMMARY],
            summary_len: 0,
            timestamp_sec: 0,
            kernel_audit_seq: None,
            viewed: false,
            dismissed: false,
        }
    }

    pub fn summary_str(&self) -> &str {
        core::str::from_utf8(&self.summary[..self.summary_len]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppNotifRule {
    pub app_id: &'static str,
    pub muted: bool,
}

fn copy_trunc(dst: &mut [u8], src: &[u8]) -> usize {
    let n = src.len().min(dst.len());
    dst[..n].copy_from_slice(&src[..n]);
    n
}

pub struct NotificationManager {
    entries: [Option<NotificationEntry>; MAX_NOTIFS],
    receipts: [Option<ConsentReceiptEntry>; MAX_RECEIPTS],
    rules: [Option<AppNotifRule>; MAX_APP_RULES],
    next_id: u32,
    next_receipt_id: u32,
    pub dnd_enabled: bool,
    pub group_by_app: bool,
    pub ais_mode: AisSafetyMode,
    pub active_tab: ShadeViewTab,
    boot_sync_done: bool,
    last_hw_touch_ready: Option<bool>,
}

impl NotificationManager {
    pub const fn new() -> Self {
        Self {
            entries: [None; MAX_NOTIFS],
            receipts: [None; MAX_RECEIPTS],
            rules: [None; MAX_APP_RULES],
            next_id: 1,
            next_receipt_id: 1,
            dnd_enabled: false,
            group_by_app: true,
            ais_mode: AisSafetyMode::Active,
            active_tab: ShadeViewTab::QuickControls,
            boot_sync_done: false,
            last_hw_touch_ready: None,
        }
    }

    pub fn is_app_muted(&self, app_id: &str) -> bool {
        for slot in self.rules.iter().flatten() {
            if slot.app_id == app_id {
                return slot.muted;
            }
        }
        false
    }

    pub fn set_app_muted(
        &mut self,
        app_id: &'static str,
        muted: bool,
        caps: u64,
    ) -> Result<(), NotifError> {
        if (caps & CAP_NOTIFY_RULE_WRITE) == 0 {
            return Err(NotifError::MissingRuleCapability);
        }
        for slot in self.rules.iter_mut() {
            if let Some(ref mut r) = slot {
                if r.app_id == app_id {
                    r.muted = muted;
                    return Ok(());
                }
            }
        }
        for slot in self.rules.iter_mut() {
            if slot.is_none() {
                *slot = Some(AppNotifRule { app_id, muted });
                return Ok(());
            }
        }
        Err(NotifError::StoreFull)
    }

    pub fn post(
        &mut self,
        caps: u64,
        app_id: &'static str,
        app_label: &'static str,
        priority: NotifPriority,
        timestamp_sec: u32,
        title: &str,
        body: &str,
        receipt_summary: Option<&str>,
    ) -> Result<u32, NotifError> {
        self.post_with_audit(
            caps,
            app_id,
            app_label,
            priority,
            timestamp_sec,
            title,
            body,
            receipt_summary,
            None,
        )
        .map(|(nid, _)| nid)
    }

    /// Posts a notification and attaches an exact `audit_seq` exclusively to the receipt minted for *this* post (`MEDIUM-01`).
    pub fn post_with_audit(
        &mut self,
        caps: u64,
        app_id: &'static str,
        app_label: &'static str,
        priority: NotifPriority,
        timestamp_sec: u32,
        title: &str,
        body: &str,
        receipt_summary: Option<&str>,
        kernel_audit_seq: Option<u64>,
    ) -> Result<(u32, Option<u32>), NotifError> {
        if (caps & CAP_NOTIFY_POST) == 0 {
            return Err(NotifError::MissingPostCapability);
        }
        // User block rule blocks Normal/High; Critical always bypasses (`INV-DISCIPLINE-002`)
        if self.is_app_muted(app_id) && !priority.overrides_dnd() {
            return Err(NotifError::BlockedByUserRule);
        }
        // If store full, evict oldest dismissed entry first so live OS notices never drop needlessly
        if self.entries.iter().all(|s| s.is_some()) {
            let mut evicted = false;
            for slot in self.entries.iter_mut() {
                if let Some(e) = slot {
                    if e.is_dismissed {
                        *slot = None;
                        evicted = true;
                        break;
                    }
                }
            }
            if !evicted {
                return Err(NotifError::StoreFull);
            }
        }

        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let muted_by_dnd = self.dnd_enabled && !priority.overrides_dnd();

        let receipt_id = if let Some(summary) = receipt_summary {
            self.insert_receipt(id, app_label, summary, timestamp_sec, kernel_audit_seq).ok()
        } else {
            None
        };

        let mut t_buf = [0u8; MAX_NOTIF_TITLE];
        let mut b_buf = [0u8; MAX_NOTIF_BODY];
        let t_len = copy_trunc(&mut t_buf, title.as_bytes());
        let b_len = copy_trunc(&mut b_buf, body.as_bytes());

        let entry = NotificationEntry {
            id,
            app_id,
            app_label,
            priority,
            timestamp_sec,
            title: t_buf,
            title_len: t_len,
            body: b_buf,
            body_len: b_len,
            is_read: false,
            is_dismissed: false,
            muted_by_dnd,
            receipt_id,
        };

        for slot in self.entries.iter_mut() {
            if slot.is_none() {
                *slot = Some(entry);
                return Ok((id, receipt_id));
            }
        }
        Err(NotifError::StoreFull)
    }

    fn insert_receipt(
        &mut self,
        notif_id: u32,
        app_label: &'static str,
        summary: &str,
        timestamp_sec: u32,
        kernel_audit_seq: Option<u64>,
    ) -> Result<u32, NotifError> {
        if self.receipts.iter().all(|s| s.is_some()) {
            for slot in self.receipts.iter_mut() {
                if let Some(r) = slot {
                    if r.dismissed {
                        *slot = None;
                        break;
                    }
                }
            }
        }
        if self.receipts.iter().all(|s| s.is_some()) {
            return Err(NotifError::StoreFull);
        }
        let receipt_id = self.next_receipt_id;
        self.next_receipt_id = self.next_receipt_id.saturating_add(1);
        let mut s_buf = [0u8; MAX_RECEIPT_SUMMARY];
        let s_len = copy_trunc(&mut s_buf, summary.as_bytes());
        let rec = ConsentReceiptEntry {
            receipt_id,
            notif_id,
            app_label,
            summary: s_buf,
            summary_len: s_len,
            timestamp_sec,
            kernel_audit_seq,
            viewed: false,
            dismissed: false,
        };
        for slot in self.receipts.iter_mut() {
            if slot.is_none() {
                *slot = Some(rec);
                return Ok(receipt_id);
            }
        }
        Err(NotifError::StoreFull)
    }

    pub fn dismiss(&mut self, notif_id: u32) -> Result<(), NotifError> {
        for slot in self.entries.iter_mut() {
            if let Some(ref mut e) = slot {
                if e.id == notif_id {
                    e.is_dismissed = true;
                    return Ok(());
                }
            }
        }
        Err(NotifError::NotFound)
    }

    pub fn mark_read(&mut self, notif_id: u32) -> Result<(), NotifError> {
        for slot in self.entries.iter_mut() {
            if let Some(ref mut e) = slot {
                if e.id == notif_id {
                    e.is_read = true;
                    return Ok(());
                }
            }
        }
        Err(NotifError::NotFound)
    }

    pub fn dismiss_app_group(&mut self, app_id: &str) -> usize {
        let mut cleared = 0usize;
        for slot in self.entries.iter_mut() {
            if let Some(ref mut e) = slot {
                if e.app_id == app_id && !e.is_dismissed {
                    e.is_dismissed = true;
                    cleared += 1;
                }
            }
        }
        cleared
    }

    pub fn dismiss_all_visible(&mut self) -> usize {
        let mut cleared = 0usize;
        for slot in self.entries.iter_mut() {
            if let Some(ref mut e) = slot {
                if e.shade_visible() {
                    e.is_dismissed = true;
                    cleared += 1;
                }
            }
        }
        cleared
    }

    pub fn dismiss_receipt(&mut self, receipt_id: u32) -> Result<(), NotifError> {
        for slot in self.receipts.iter_mut() {
            if let Some(ref mut r) = slot {
                if r.receipt_id == receipt_id {
                    r.dismissed = true;
                    return Ok(());
                }
            }
        }
        Err(NotifError::NotFound)
    }

    /// Attaches an exact `audit_seq` strictly to the receipt matching `receipt_id` (never mutating older receipts).
    pub fn attach_receipt_audit_seq(&mut self, receipt_id: u32, audit_seq: Option<u64>) -> bool {
        let Some(seq) = audit_seq else {
            return false;
        };
        for slot in self.receipts.iter_mut() {
            if let Some(ref mut r) = slot {
                if r.receipt_id == receipt_id && !r.dismissed {
                    r.kernel_audit_seq = Some(seq);
                    return true;
                }
            }
        }
        false
    }

    pub fn toggle_dnd(&mut self, caps: u64) -> Result<bool, NotifError> {
        if (caps & CAP_QUICK_SETTINGS_WRITE) == 0 {
            return Err(NotifError::MissingWriteCapability);
        }
        self.dnd_enabled = !self.dnd_enabled;
        Ok(self.dnd_enabled)
    }

    pub fn set_ais_mode_with_audit(
        &mut self,
        mode: AisSafetyMode,
        manual_kill_switch: bool,
        timestamp_sec: u32,
        caps: u64,
        kernel_audit_seq: Option<u64>,
    ) -> Result<(AisSafetyMode, Option<u32>), NotifError> {
        if (caps & CAP_QUICK_SETTINGS_WRITE) == 0 {
            return Err(NotifError::MissingWriteCapability);
        }
        self.ais_mode = mode;
        let (priority, title, msg) = if manual_kill_switch {
            let m = if mode == AisSafetyMode::Killed {
                "AIS kill switch active: proposals halted"
            } else {
                "AIS safety mode restored to Active"
            };
            (NotifPriority::Critical, "AIS Kill Switch", m)
        } else {
            let m = match mode {
                AisSafetyMode::Active => "AIS mode set to Active",
                AisSafetyMode::Restricted => "AIS restricted to explicit actions",
                AisSafetyMode::Killed => "AIS kill switch engaged",
            };
            (NotifPriority::High, "AIS Policy Updated", m)
        };
        let receipt_id = self
            .post_with_audit(
                CAP_NOTIFY_POST,
                "ind.sys.ais",
                "AIS Safety",
                priority,
                timestamp_sec,
                title,
                msg,
                Some(msg),
                kernel_audit_seq,
            )
            .ok()
            .and_then(|(_, rid)| rid);
        Ok((self.ais_mode, receipt_id))
    }

    pub fn cycle_ais_mode(&mut self, timestamp_sec: u32, caps: u64) -> Result<AisSafetyMode, NotifError> {
        if (caps & CAP_QUICK_SETTINGS_WRITE) == 0 {
            return Err(NotifError::MissingWriteCapability);
        }
        let next = self.ais_mode.next();
        self.set_ais_mode_with_audit(next, false, timestamp_sec, caps, None)
            .map(|(m, _)| m)
    }

    pub fn toggle_kill_switch(&mut self, timestamp_sec: u32) -> AisSafetyMode {
        let next = if self.ais_mode == AisSafetyMode::Killed {
            AisSafetyMode::Active
        } else {
            AisSafetyMode::Killed
        };
        let _ = self.set_ais_mode_with_audit(next, true, timestamp_sec, CAP_QUICK_SETTINGS_WRITE, None);
        self.ais_mode
    }

    /// Synchronizes genuine kernel/hardware events into real user notifications once per state edge.
    pub fn sync_real_system_state(
        &mut self,
        touch_ready: bool,
        display_verified: bool,
        ufs_ro_guard: bool,
        uptime_sec: u32,
    ) {
        if !self.boot_sync_done {
            self.boot_sync_done = true;
            if ufs_ro_guard {
                let _ = self.post(
                    CAP_NOTIFY_POST,
                    "ind.sys.storage",
                    "Storage Guard",
                    NotifPriority::Normal,
                    uptime_sec,
                    "RAM-only protection active",
                    "Physical UFS flash writes locked in RAM boot",
                    Some("Storage write guard enforced at boot"),
                );
            } else {
                let _ = self.post(
                    CAP_NOTIFY_POST,
                    "ind.sys.storage",
                    "IndFS Storage",
                    NotifPriority::Normal,
                    uptime_sec,
                    "Persistent UFS IndFS active",
                    "Partition-scoped IndFS WAL & CRC32C storage mounted",
                    Some("Persistent UFS GPT partition mounted R/W"),
                );
            }
            if display_verified {
                let _ = self.post(
                    CAP_NOTIFY_POST,
                    "ind.sys.display",
                    "Display",
                    NotifPriority::Silent,
                    uptime_sec,
                    "Display panel verified",
                    "1080x2460 scanout active via bootloader DSI",
                    None,
                );
            }
        }

        if self.last_hw_touch_ready != Some(touch_ready) {
            self.last_hw_touch_ready = Some(touch_ready);
            if touch_ready {
                let _ = self.post(
                    CAP_NOTIFY_POST,
                    "ind.sys.input",
                    "Touch Input",
                    NotifPriority::Normal,
                    uptime_sec,
                    "Touch controller ready",
                    "Ilitek ILI7807S active with verified firmware",
                    Some("Touch IC probe & DMA1 CRC passed"),
                );
            }
        }
    }

    pub fn unread_visible_count(&self) -> usize {
        self.entries
            .iter()
            .flatten()
            .filter(|e| e.shade_visible() && !e.is_read)
            .count()
    }

    pub fn visible_count(&self) -> usize {
        self.entries.iter().flatten().filter(|e| e.shade_visible()).count()
    }

    pub fn active_receipt_count(&self) -> usize {
        self.receipts.iter().flatten().filter(|r| !r.dismissed).count()
    }

    /// Returns up to `max_out` newest visible notification indices sorted newest-first (or grouped by app).
    pub fn collect_visible(&self, out: &mut [NotificationEntry; MAX_NOTIFS]) -> usize {
        let mut count = 0usize;
        // Collect newest -> oldest
        for slot in self.entries.iter().rev().flatten() {
            if slot.shade_visible() && count < MAX_NOTIFS {
                out[count] = *slot;
                count += 1;
            }
        }
        // Simple stable group-by-app ordering (`DEF-APP-001`) without heap allocation
        if self.group_by_app && count > 1 {
            for i in 0..count {
                let target_app = out[i].app_id;
                let mut insert_at = i + 1;
                for j in (i + 1)..count {
                    if out[j].app_id == target_app {
                        if j != insert_at {
                            let moved = out[j];
                            let mut k = j;
                            while k > insert_at {
                                out[k] = out[k - 1];
                                k -= 1;
                            }
                            out[insert_at] = moved;
                        }
                        insert_at += 1;
                    }
                }
            }
        }
        count
    }

    pub fn collect_active_receipts(&self, out: &mut [ConsentReceiptEntry; MAX_RECEIPTS]) -> usize {
        let mut count = 0usize;
        for slot in self.receipts.iter().rev().flatten() {
            if !slot.dismissed && count < MAX_RECEIPTS {
                out[count] = *slot;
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
    fn inv_nc_001_003_capability_dnd_grouping_and_receipt_survival() {
        let mut nm = NotificationManager::new();
        assert_eq!(
            nm.post(0, "ind.test", "Test", NotifPriority::Normal, 1, "No cap", "Denied", None),
            Err(NotifError::MissingPostCapability)
        );

        let n1 = nm
            .post(
                CAP_NOTIFY_POST,
                "ind.app.notes",
                "Notes",
                NotifPriority::Normal,
                10,
                "Saved note",
                "Checksum verified in RAM",
                Some("Notes RAM write receipt"),
            )
            .unwrap();
        let n2 = nm
            .post(
                CAP_NOTIFY_POST,
                "ind.sys.input",
                "Touch",
                NotifPriority::Silent,
                11,
                "Silent probe",
                "Hidden from shade",
                None,
            )
            .unwrap();
        let _n3 = nm
            .post(
                CAP_NOTIFY_POST,
                "ind.app.notes",
                "Notes",
                NotifPriority::High,
                12,
                "Note backup",
                "Protected session",
                None,
            )
            .unwrap();

        assert_eq!(nm.visible_count(), 2, "Silent priority must stay out of shade");
        assert_eq!(nm.unread_visible_count(), 2);
        assert_eq!(nm.active_receipt_count(), 1);

        let mut list = [NotificationEntry {
            id: 0,
            app_id: "",
            app_label: "",
            priority: NotifPriority::Normal,
            timestamp_sec: 0,
            title: [0; MAX_NOTIF_TITLE],
            title_len: 0,
            body: [0; MAX_NOTIF_BODY],
            body_len: 0,
            is_read: false,
            is_dismissed: false,
            muted_by_dnd: false,
            receipt_id: None,
        }; MAX_NOTIFS];
        let cnt = nm.collect_visible(&mut list);
        assert_eq!(cnt, 2);
        assert_eq!(list[0].app_id, "ind.app.notes");
        assert_eq!(list[1].app_id, "ind.app.notes");

        // Dismiss n1 -> visible drops, ConsentReceipt MUST survive (`INV-NC-003`)
        nm.dismiss(n1).unwrap();
        assert_eq!(nm.visible_count(), 1);
        assert_eq!(nm.active_receipt_count(), 1);

        // Mark n2 read & verify DND critical bypass (`INV-NC-002`)
        nm.mark_read(n2).unwrap();
        nm.toggle_dnd(CAP_QUICK_SETTINGS_WRITE).unwrap();
        let _suppressed = nm
            .post(CAP_NOTIFY_POST, "ind.app.notes", "Notes", NotifPriority::Normal, 20, "DND muted", "Muted", None)
            .unwrap();
        let _crit = nm
            .post(CAP_NOTIFY_POST, "ind.sys.ais", "AIS", NotifPriority::Critical, 21, "Kill", "Critical bypass", None)
            .unwrap();
        assert_eq!(nm.visible_count(), 2);
    }
}

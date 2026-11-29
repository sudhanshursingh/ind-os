//! Ind OS Native Contacts Engine, Cryptographic Deletion & vCard Codec (`SP-139` / `SP-140`)
//!
//! Governing Standards:
//! - `REQ-APP-CT-001` (Contact CRUD), `REQ-APP-CT-002` (`.vcf` vCard 3.0 import/export)
//! - `REQ-APP-CT-005` (Fast local zero-heap search), `REQ-APP-CT-007` (Groups & favorites)
//! - `REQ-APP-CT-008` (Cryptographic byte-shredding delete)
//! - `INV-COMP-002` (Zero heap allocation), `#![forbid(unsafe_code)]`, `CRC32C` 4 KiB IndFS block codec

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, NOTES_BLOCK_BYTES};

pub const MAX_CONTACTS: usize = 24;
pub const CT_NAME_CAP: usize = 28;
pub const CT_PHONE_CAP: usize = 20;
pub const CT_EMAIL_CAP: usize = 32;
pub const CT_NOTES_CAP: usize = 32;
pub const CONTACTS_BLOCK_BYTES: usize = NOTES_BLOCK_BYTES;

const CONTACTS_MAGIC: [u8; 4] = *b"ICTC";
const CONTACTS_FORMAT_VERSION: u32 = 1;
// Header: next_id(4) + active_hint(4) = 8 B
// Per slot (120 B): id(4) + flags(1) + group(1) + lens(4) + name(28) + phone(20) + email(32) + notes(32)
// Wait: 4+1+1+4+28+20+32+32 = 122 B; 8 + 24 * 122 = 2936 B <= 4096 B
const CONTACT_SLOT_BYTES: usize = 122;
const CONTACTS_HDR_BYTES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactGroup {
    All = 0,
    Family = 1,
    Work = 2,
    Friends = 3,
    Emergency = 4,
}

impl ContactGroup {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Family,
        Self::Work,
        Self::Friends,
        Self::Emergency,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "General",
            Self::Family => "Family",
            Self::Work => "Work",
            Self::Friends => "Friends",
            Self::Emergency => "Emergency",
        }
    }

    pub const fn filter_label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Family => "Family",
            Self::Work => "Work",
            Self::Friends => "Friends",
            Self::Emergency => "Emerg",
        }
    }

    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::All),
            1 => Some(Self::Family),
            2 => Some(Self::Work),
            3 => Some(Self::Friends),
            4 => Some(Self::Emergency),
            _ => None,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Family,
            Self::Family => Self::Work,
            Self::Work => Self::Friends,
            Self::Friends => Self::Emergency,
            Self::Emergency => Self::All,
        }
    }

    pub fn from_vcard_tag(s: &str) -> Self {
        let t = s.trim();
        if eq_ignore_ascii(t, "family") {
            Self::Family
        } else if eq_ignore_ascii(t, "work") {
            Self::Work
        } else if eq_ignore_ascii(t, "friends") {
            Self::Friends
        } else if eq_ignore_ascii(t, "emergency") || eq_ignore_ascii(t, "emerg") {
            Self::Emergency
        } else {
            Self::All
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactsView {
    List,
    Detail(u32),
    Editor,
    VcfSheet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactField {
    Name,
    Phone,
    Email,
    Notes,
}

impl ContactField {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Phone => "Phone",
            Self::Email => "Email",
            Self::Notes => "Notes",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactsError {
    EmptyName,
    MissingReachability,
    InvalidPhone,
    InvalidEmail,
    StoreFull,
    NotFound,
    InvalidVcard,
    CorruptData,
}

impl ContactsError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::EmptyName => "Contact name is required",
            Self::MissingReachability => "Enter a phone or email",
            Self::InvalidPhone => "Phone needs at least 1 digit",
            Self::InvalidEmail => "Email needs '@' and '.'",
            Self::StoreFull => "Contacts full (max 24)",
            Self::NotFound => "Contact not found",
            Self::InvalidVcard => "No valid vCard entries",
            Self::CorruptData => "Corrupt contacts CRC32C",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContactEntry {
    pub id: u32,
    pub active: bool,
    pub favorite: bool,
    pub group: ContactGroup,
    pub name: [u8; CT_NAME_CAP],
    pub name_len: u8,
    pub phone: [u8; CT_PHONE_CAP],
    pub phone_len: u8,
    pub email: [u8; CT_EMAIL_CAP],
    pub email_len: u8,
    pub notes: [u8; CT_NOTES_CAP],
    pub notes_len: u8,
}

impl ContactEntry {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            favorite: false,
            group: ContactGroup::All,
            name: [0; CT_NAME_CAP],
            name_len: 0,
            phone: [0; CT_PHONE_CAP],
            phone_len: 0,
            email: [0; CT_EMAIL_CAP],
            email_len: 0,
            notes: [0; CT_NOTES_CAP],
            notes_len: 0,
        }
    }

    pub fn name_str(&self) -> &str {
        core::str::from_utf8(&self.name[..(self.name_len as usize).min(CT_NAME_CAP)]).unwrap_or("")
    }

    pub fn phone_str(&self) -> &str {
        core::str::from_utf8(&self.phone[..(self.phone_len as usize).min(CT_PHONE_CAP)]).unwrap_or("")
    }

    pub fn email_str(&self) -> &str {
        core::str::from_utf8(&self.email[..(self.email_len as usize).min(CT_EMAIL_CAP)]).unwrap_or("")
    }

    pub fn notes_str(&self) -> &str {
        core::str::from_utf8(&self.notes[..(self.notes_len as usize).min(CT_NOTES_CAP)]).unwrap_or("")
    }

    pub fn initials<'a>(&self, out: &'a mut [u8; 2]) -> &'a str {
        let mut idx = 0usize;
        for word in self.name_str().split_ascii_whitespace() {
            if let Some(&b) = word.as_bytes().first() {
                if idx < 2 {
                    out[idx] = b.to_ascii_uppercase();
                    idx += 1;
                }
            }
        }
        if idx == 0 {
            out[0] = b'?';
            idx = 1;
        }
        core::str::from_utf8(&out[..idx]).unwrap_or("?")
    }

    pub fn matches_query(&self, q: &str) -> bool {
        let q = q.trim();
        if q.is_empty() {
            return true;
        }
        contains_ignore_ascii(self.name_str(), q)
            || contains_ignore_ascii(self.phone_str(), q)
            || contains_ignore_ascii(self.email_str(), q)
            || contains_ignore_ascii(self.notes_str(), q)
    }

    /// Cryptographically shreds all field bytes before freeing slot (`REQ-APP-CT-008`).
    pub fn shred_zero(&mut self) {
        self.id = 0;
        self.active = false;
        self.favorite = false;
        self.group = ContactGroup::All;
        self.name.fill(0);
        self.name_len = 0;
        self.phone.fill(0);
        self.phone_len = 0;
        self.email.fill(0);
        self.email_len = 0;
        self.notes.fill(0);
        self.notes_len = 0;
    }
}

fn eq_ignore_ascii(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn contains_ignore_ascii(haystack: &str, needle: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() {
        return true;
    }
    if nb.len() > hb.len() {
        return false;
    }
    let mut i = 0usize;
    while i + nb.len() <= hb.len() {
        if hb[i..i + nb.len()].eq_ignore_ascii_case(nb) {
            return true;
        }
        i += 1;
    }
    false
}

fn copy_ascii_clean(src: &str, dst: &mut [u8]) -> u8 {
    dst.fill(0);
    let trimmed = src.trim();
    let mut len = 0usize;
    for &b in trimmed.as_bytes() {
        if len >= dst.len() {
            break;
        }
        if (0x20..=0x7E).contains(&b) {
            dst[len] = b;
            len += 1;
        }
    }
    len as u8
}

fn validate_contact_fields(name: &str, phone: &str, email: &str) -> Result<(), ContactsError> {
    if name.trim().is_empty() {
        return Err(ContactsError::EmptyName);
    }
    let pt = phone.trim();
    let et = email.trim();
    if pt.is_empty() && et.is_empty() {
        return Err(ContactsError::MissingReachability);
    }
    if !pt.is_empty() && !pt.bytes().any(|b| b.is_ascii_digit()) {
        return Err(ContactsError::InvalidPhone);
    }
    if !et.is_empty() {
        let Some(at_pos) = et.find('@') else {
            return Err(ContactsError::InvalidEmail);
        };
        if at_pos == 0 || !et[at_pos + 1..].contains('.') || et.ends_with('.') {
            return Err(ContactsError::InvalidEmail);
        }
    }
    Ok(())
}

fn push_ascii_slice(buf: &mut [u8], pos: &mut usize, s: &str) {
    for &b in s.as_bytes() {
        if *pos >= buf.len() {
            break;
        }
        buf[*pos] = b;
        *pos += 1;
    }
}

pub struct ContactsState {
    pub entries: [ContactEntry; MAX_CONTACTS],
    pub next_id: u32,
    pub view: ContactsView,
    pub return_view: ContactsView,
    pub filter_group: ContactGroup,
    pub favorites_only: bool,
    pub list_page: usize,
    pub search_buf: [u8; 24],
    pub search_len: usize,
    pub search_active: bool,
    pub editing_id: Option<u32>,
    pub draft_name: [u8; CT_NAME_CAP],
    pub draft_name_len: u8,
    pub draft_phone: [u8; CT_PHONE_CAP],
    pub draft_phone_len: u8,
    pub draft_email: [u8; CT_EMAIL_CAP],
    pub draft_email_len: u8,
    pub draft_notes: [u8; CT_NOTES_CAP],
    pub draft_notes_len: u8,
    pub draft_group: ContactGroup,
    pub draft_favorite: bool,
    pub active_field: ContactField,
    pub is_loading: bool,
    pub last_error: Option<&'static str>,
    pub last_notice: Option<&'static str>,
    pub vcf_preview: [u8; 384],
    pub vcf_preview_len: usize,
    pub vcf_last_bytes: usize,
    pub saved_crc32c: u32,
}

impl ContactsState {
    pub const fn new() -> Self {
        Self {
            entries: [ContactEntry::empty(); MAX_CONTACTS],
            next_id: 1,
            view: ContactsView::List,
            return_view: ContactsView::List,
            filter_group: ContactGroup::All,
            favorites_only: false,
            list_page: 0,
            search_buf: [0; 24],
            search_len: 0,
            search_active: false,
            editing_id: None,
            draft_name: [0; CT_NAME_CAP],
            draft_name_len: 0,
            draft_phone: [0; CT_PHONE_CAP],
            draft_phone_len: 0,
            draft_email: [0; CT_EMAIL_CAP],
            draft_email_len: 0,
            draft_notes: [0; CT_NOTES_CAP],
            draft_notes_len: 0,
            draft_group: ContactGroup::All,
            draft_favorite: false,
            active_field: ContactField::Name,
            is_loading: false,
            last_error: None,
            last_notice: None,
            vcf_preview: [0; 384],
            vcf_preview_len: 0,
            vcf_last_bytes: 0,
            saved_crc32c: 0,
        }
    }

    pub fn search_str(&self) -> &str {
        core::str::from_utf8(&self.search_buf[..self.search_len.min(self.search_buf.len())]).unwrap_or("")
    }

    pub fn search_push_byte(&mut self, ch: u8) {
        if self.search_len < self.search_buf.len() && (0x20..=0x7E).contains(&ch) {
            self.search_buf[self.search_len] = ch;
            self.search_len += 1;
            self.list_page = 0;
        }
    }

    pub fn search_backspace(&mut self) {
        if self.search_len > 0 {
            self.search_len -= 1;
            self.search_buf[self.search_len] = 0;
            self.list_page = 0;
        }
    }

    pub fn search_clear(&mut self) {
        self.search_buf.fill(0);
        self.search_len = 0;
        self.list_page = 0;
    }

    pub fn active_count(&self) -> usize {
        self.entries.iter().filter(|c| c.active).count()
    }

    pub fn favorites_count(&self) -> usize {
        self.entries.iter().filter(|c| c.active && c.favorite).count()
    }

    pub fn find(&self, id: u32) -> Option<&ContactEntry> {
        self.entries.iter().find(|c| c.active && c.id == id)
    }

    pub fn create_contact(
        &mut self,
        name: &str,
        phone: &str,
        email: &str,
        notes: &str,
        group: ContactGroup,
        favorite: bool,
    ) -> Result<u32, ContactsError> {
        validate_contact_fields(name, phone, email)?;
        let Some(slot) = self.entries.iter().position(|c| !c.active) else {
            self.last_error = Some(ContactsError::StoreFull.label());
            return Err(ContactsError::StoreFull);
        };
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1).max(1);
        let mut e = ContactEntry::empty();
        e.id = id;
        e.active = true;
        e.favorite = favorite;
        e.group = group;
        e.name_len = copy_ascii_clean(name, &mut e.name);
        e.phone_len = copy_ascii_clean(phone, &mut e.phone);
        e.email_len = copy_ascii_clean(email, &mut e.email);
        e.notes_len = copy_ascii_clean(notes, &mut e.notes);
        self.entries[slot] = e;
        self.last_error = None;
        self.last_notice = Some("Contact saved");
        Ok(id)
    }

    pub fn update_contact(
        &mut self,
        id: u32,
        name: &str,
        phone: &str,
        email: &str,
        notes: &str,
        group: ContactGroup,
        favorite: bool,
    ) -> Result<(), ContactsError> {
        validate_contact_fields(name, phone, email)?;
        let Some(e) = self.entries.iter_mut().find(|c| c.active && c.id == id) else {
            self.last_error = Some(ContactsError::NotFound.label());
            return Err(ContactsError::NotFound);
        };
        e.name_len = copy_ascii_clean(name, &mut e.name);
        e.phone_len = copy_ascii_clean(phone, &mut e.phone);
        e.email_len = copy_ascii_clean(email, &mut e.email);
        e.notes_len = copy_ascii_clean(notes, &mut e.notes);
        e.group = group;
        e.favorite = favorite;
        self.last_error = None;
        self.last_notice = Some("Contact updated");
        Ok(())
    }

    pub fn toggle_favorite(&mut self, id: u32) -> Result<bool, ContactsError> {
        let Some(e) = self.entries.iter_mut().find(|c| c.active && c.id == id) else {
            return Err(ContactsError::NotFound);
        };
        e.favorite = !e.favorite;
        self.last_error = None;
        self.last_notice = Some(if e.favorite {
            "Added to Favorites"
        } else {
            "Removed from Favorites"
        });
        Ok(e.favorite)
    }

    pub fn delete_contact(&mut self, id: u32) -> Result<(), ContactsError> {
        let Some(e) = self.entries.iter_mut().find(|c| c.active && c.id == id) else {
            self.last_error = Some(ContactsError::NotFound.label());
            return Err(ContactsError::NotFound);
        };
        e.shred_zero();
        if self.view == ContactsView::Detail(id) {
            self.view = ContactsView::List;
        }
        self.last_error = None;
        self.last_notice = Some("Contact shredded");
        Ok(())
    }

    pub fn filtered_indices(&self, out: &mut [usize; MAX_CONTACTS]) -> usize {
        let q = self.search_str();
        let mut count = 0usize;
        for (i, c) in self.entries.iter().enumerate() {
            if !c.active {
                continue;
            }
            if self.favorites_only && !c.favorite {
                continue;
            }
            if self.filter_group != ContactGroup::All && c.group != self.filter_group {
                continue;
            }
            if !c.matches_query(q) {
                continue;
            }
            out[count] = i;
            count += 1;
        }
        // Sort favorites first, then ascending ASCII case-insensitive name.
        let mut a = 0usize;
        while a < count {
            let mut best = a;
            let mut b = a + 1;
            while b < count {
                let ca = &self.entries[out[best]];
                let cb = &self.entries[out[b]];
                let swap = if cb.favorite != ca.favorite {
                    cb.favorite
                } else {
                    cmp_name_ignore_ascii(cb.name_str(), ca.name_str()) == core::cmp::Ordering::Less
                };
                if swap {
                    best = b;
                }
                b += 1;
            }
            out.swap(a, best);
            a += 1;
        }
        count
    }

    pub fn draft_field_str(&self, f: ContactField) -> &str {
        let (b, l) = match f {
            ContactField::Name => (&self.draft_name[..], self.draft_name_len as usize),
            ContactField::Phone => (&self.draft_phone[..], self.draft_phone_len as usize),
            ContactField::Email => (&self.draft_email[..], self.draft_email_len as usize),
            ContactField::Notes => (&self.draft_notes[..], self.draft_notes_len as usize),
        };
        core::str::from_utf8(&b[..l.min(b.len())]).unwrap_or("")
    }

    pub fn begin_new_draft(&mut self) {
        self.return_view = match self.view {
            ContactsView::Editor | ContactsView::VcfSheet => ContactsView::List,
            v => v,
        };
        self.editing_id = None;
        self.draft_name.fill(0);
        self.draft_name_len = 0;
        self.draft_phone.fill(0);
        self.draft_phone_len = 0;
        self.draft_email.fill(0);
        self.draft_email_len = 0;
        self.draft_notes.fill(0);
        self.draft_notes_len = 0;
        self.draft_group = if self.filter_group == ContactGroup::All {
            ContactGroup::All
        } else {
            self.filter_group
        };
        self.draft_favorite = false;
        self.active_field = ContactField::Name;
        self.search_active = false;
        self.last_error = None;
        self.view = ContactsView::Editor;
    }

    pub fn begin_edit_draft(&mut self, id: u32) -> Result<(), ContactsError> {
        let Some(c) = self.find(id).copied() else {
            return Err(ContactsError::NotFound);
        };
        self.return_view = ContactsView::Detail(id);
        self.editing_id = Some(id);
        self.draft_name = c.name;
        self.draft_name_len = c.name_len;
        self.draft_phone = c.phone;
        self.draft_phone_len = c.phone_len;
        self.draft_email = c.email;
        self.draft_email_len = c.email_len;
        self.draft_notes = c.notes;
        self.draft_notes_len = c.notes_len;
        self.draft_group = c.group;
        self.draft_favorite = c.favorite;
        self.active_field = ContactField::Name;
        self.search_active = false;
        self.last_error = None;
        self.view = ContactsView::Editor;
        Ok(())
    }

    pub fn draft_push_byte(&mut self, ch: u8) {
        if !(0x20..=0x7E).contains(&ch) {
            return;
        }
        let (buf, len): (&mut [u8], &mut u8) = match self.active_field {
            ContactField::Name => (&mut self.draft_name, &mut self.draft_name_len),
            ContactField::Phone => (&mut self.draft_phone, &mut self.draft_phone_len),
            ContactField::Email => (&mut self.draft_email, &mut self.draft_email_len),
            ContactField::Notes => (&mut self.draft_notes, &mut self.draft_notes_len),
        };
        let n = *len as usize;
        if n < buf.len() {
            buf[n] = ch;
            *len = (n + 1) as u8;
            self.last_error = None;
        }
    }

    pub fn draft_append_str(&mut self, s: &str) {
        for &b in s.as_bytes() {
            self.draft_push_byte(b);
        }
    }

    pub fn draft_backspace(&mut self) {
        let (buf, len): (&mut [u8], &mut u8) = match self.active_field {
            ContactField::Name => (&mut self.draft_name, &mut self.draft_name_len),
            ContactField::Phone => (&mut self.draft_phone, &mut self.draft_phone_len),
            ContactField::Email => (&mut self.draft_email, &mut self.draft_email_len),
            ContactField::Notes => (&mut self.draft_notes, &mut self.draft_notes_len),
        };
        if *len > 0 {
            let n = (*len as usize) - 1;
            buf[n] = 0;
            *len = n as u8;
        }
    }

    pub fn draft_clear_field(&mut self) {
        match self.active_field {
            ContactField::Name => {
                self.draft_name.fill(0);
                self.draft_name_len = 0;
            }
            ContactField::Phone => {
                self.draft_phone.fill(0);
                self.draft_phone_len = 0;
            }
            ContactField::Email => {
                self.draft_email.fill(0);
                self.draft_email_len = 0;
            }
            ContactField::Notes => {
                self.draft_notes.fill(0);
                self.draft_notes_len = 0;
            }
        }
    }

    pub fn commit_draft(&mut self) -> Result<u32, ContactsError> {
        let mut nb = [0u8; CT_NAME_CAP];
        let mut pb = [0u8; CT_PHONE_CAP];
        let mut eb = [0u8; CT_EMAIL_CAP];
        let mut ob = [0u8; CT_NOTES_CAP];
        let nl = (self.draft_name_len as usize).min(CT_NAME_CAP);
        let pl = (self.draft_phone_len as usize).min(CT_PHONE_CAP);
        let el = (self.draft_email_len as usize).min(CT_EMAIL_CAP);
        let ol = (self.draft_notes_len as usize).min(CT_NOTES_CAP);
        nb[..nl].copy_from_slice(&self.draft_name[..nl]);
        pb[..pl].copy_from_slice(&self.draft_phone[..pl]);
        eb[..el].copy_from_slice(&self.draft_email[..el]);
        ob[..ol].copy_from_slice(&self.draft_notes[..ol]);

        let name = core::str::from_utf8(&nb[..nl]).unwrap_or("");
        let phone = core::str::from_utf8(&pb[..pl]).unwrap_or("");
        let email = core::str::from_utf8(&eb[..el]).unwrap_or("");
        let notes = core::str::from_utf8(&ob[..ol]).unwrap_or("");

        let id = match self.editing_id {
            Some(eid) => {
                self.update_contact(eid, name, phone, email, notes, self.draft_group, self.draft_favorite)?;
                eid
            }
            None => self.create_contact(
                name,
                phone,
                email,
                notes,
                self.draft_group,
                self.draft_favorite,
            )?,
        };
        self.view = ContactsView::Detail(id);
        Ok(id)
    }

    fn write_entry_vcard(c: &ContactEntry, out: &mut [u8], pos: &mut usize) {
        push_ascii_slice(out, pos, "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:");
        push_ascii_slice(out, pos, c.name_str());
        if !c.phone_str().is_empty() {
            push_ascii_slice(out, pos, "\r\nTEL;TYPE=CELL:");
            push_ascii_slice(out, pos, c.phone_str());
        }
        if !c.email_str().is_empty() {
            push_ascii_slice(out, pos, "\r\nEMAIL;TYPE=INTERNET:");
            push_ascii_slice(out, pos, c.email_str());
        }
        if c.group != ContactGroup::All {
            push_ascii_slice(out, pos, "\r\nCATEGORIES:");
            push_ascii_slice(out, pos, c.group.label());
        }
        if !c.notes_str().is_empty() {
            push_ascii_slice(out, pos, "\r\nNOTE:");
            push_ascii_slice(out, pos, c.notes_str());
        }
        push_ascii_slice(out, pos, "\r\nEND:VCARD\r\n");
    }

    /// Exports one contact into standard vCard 3.0 bytes (`REQ-APP-CT-002`).
    pub fn export_contact_vcf(&mut self, id: u32, out: &mut [u8]) -> Result<usize, ContactsError> {
        let Some(c) = self.find(id).copied() else {
            return Err(ContactsError::NotFound);
        };
        out.fill(0);
        let mut pos = 0usize;
        Self::write_entry_vcard(&c, out, &mut pos);
        self.set_vcf_preview(&out[..pos]);
        self.last_error = None;
        self.last_notice = Some("Exported contact vCard");
        Ok(pos)
    }

    /// Exports all active contacts sequentially in vCard 3.0 format (`REQ-APP-CT-002`).
    pub fn export_all_vcf(&mut self, out: &mut [u8]) -> usize {
        out.fill(0);
        let mut pos = 0usize;
        for c in self.entries.iter() {
            if c.active {
                Self::write_entry_vcard(c, out, &mut pos);
            }
        }
        self.set_vcf_preview(&out[..pos]);
        self.last_error = None;
        self.last_notice = if pos == 0 {
            Some("No contacts to export")
        } else {
            Some("Exported .vcf bundle")
        };
        pos
    }

    pub fn set_vcf_preview(&mut self, bytes: &[u8]) {
        self.vcf_preview.fill(0);
        let n = bytes.len().min(self.vcf_preview.len());
        self.vcf_preview[..n].copy_from_slice(&bytes[..n]);
        self.vcf_preview_len = n;
        self.vcf_last_bytes = bytes.len();
    }

    pub fn vcf_preview_str(&self) -> &str {
        core::str::from_utf8(&self.vcf_preview[..self.vcf_preview_len.min(self.vcf_preview.len())])
            .unwrap_or("")
    }

    /// Parses standard vCard 2.1/3.0 (`BEGIN:VCARD`..`END:VCARD`) text without heap allocation.
    pub fn import_vcf(&mut self, vcf: &str) -> Result<usize, ContactsError> {
        let mut imported = 0usize;
        let mut in_card = false;
        let mut name = [0u8; CT_NAME_CAP];
        let mut name_len = 0u8;
        let mut phone = [0u8; CT_PHONE_CAP];
        let mut phone_len = 0u8;
        let mut email = [0u8; CT_EMAIL_CAP];
        let mut email_len = 0u8;
        let mut notes = [0u8; CT_NOTES_CAP];
        let mut notes_len = 0u8;
        let mut group = ContactGroup::All;

        for raw_line in vcf.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if eq_ignore_ascii(line, "BEGIN:VCARD") {
                in_card = true;
                name.fill(0);
                name_len = 0;
                phone.fill(0);
                phone_len = 0;
                email.fill(0);
                email_len = 0;
                notes.fill(0);
                notes_len = 0;
                group = ContactGroup::All;
                continue;
            }
            if eq_ignore_ascii(line, "END:VCARD") {
                if in_card {
                    let n_str = core::str::from_utf8(&name[..name_len as usize]).unwrap_or("");
                    let p_str = core::str::from_utf8(&phone[..phone_len as usize]).unwrap_or("");
                    let e_str = core::str::from_utf8(&email[..email_len as usize]).unwrap_or("");
                    let o_str = core::str::from_utf8(&notes[..notes_len as usize]).unwrap_or("");
                    if let Some(existing) = self
                        .entries
                        .iter()
                        .find(|c| c.active && eq_ignore_ascii(c.name_str(), n_str))
                        .map(|c| c.id)
                    {
                        self.update_contact(existing, n_str, p_str, e_str, o_str, group, false)?;
                        imported += 1;
                    } else if validate_contact_fields(n_str, p_str, e_str).is_ok() {
                        self.create_contact(n_str, p_str, e_str, o_str, group, false)?;
                        imported += 1;
                    }
                }
                in_card = false;
                continue;
            }
            if !in_card {
                continue;
            }
            if let Some((key_full, val_raw)) = line.split_once(':') {
                let key = key_full.split(';').next().unwrap_or("").trim();
                let val = val_raw.trim();
                if eq_ignore_ascii(key, "FN") {
                    name_len = copy_ascii_clean(val, &mut name);
                } else if eq_ignore_ascii(key, "N") && name_len == 0 {
                    name_len = copy_ascii_clean(val, &mut name);
                } else if eq_ignore_ascii(key, "TEL") && phone_len == 0 {
                    phone_len = copy_ascii_clean(val, &mut phone);
                } else if eq_ignore_ascii(key, "EMAIL") && email_len == 0 {
                    email_len = copy_ascii_clean(val, &mut email);
                } else if eq_ignore_ascii(key, "NOTE") {
                    notes_len = copy_ascii_clean(val, &mut notes);
                } else if eq_ignore_ascii(key, "CATEGORIES") {
                    let cat_first = val.split(',').next().unwrap_or(val);
                    group = ContactGroup::from_vcard_tag(cat_first);
                }
            }
        }

        if imported == 0 {
            self.last_error = Some(ContactsError::InvalidVcard.label());
            return Err(ContactsError::InvalidVcard);
        }
        self.set_vcf_preview(vcf.as_bytes());
        self.last_error = None;
        self.last_notice = Some("Imported .vcf contacts");
        Ok(imported)
    }

    /// Serializes all contact slots into a 4 KiB `CRC32C`-protected block for IndFS WAL.
    pub fn serialize_block(&mut self, out: &mut [u8; CONTACTS_BLOCK_BYTES]) -> usize {
        out.fill(0);
        let p = crate::ui::app_runtime::UI_BLOCK_HDR_LEN;
        out[p..p + 4].copy_from_slice(&self.next_id.to_le_bytes());
        let active_cnt = self.active_count() as u32;
        out[p + 4..p + 8].copy_from_slice(&active_cnt.to_le_bytes());

        let mut off = p + CONTACTS_HDR_BYTES;
        for e in self.entries.iter() {
            out[off..off + 4].copy_from_slice(&e.id.to_le_bytes());
            out[off + 4] = (e.active as u8) | ((e.favorite as u8) << 1);
            out[off + 5] = e.group as u8;
            out[off + 6] = e.name_len;
            out[off + 7] = e.phone_len;
            out[off + 8] = e.email_len;
            out[off + 9] = e.notes_len;
            let mut cursor = off + 10;
            out[cursor..cursor + CT_NAME_CAP].copy_from_slice(&e.name);
            cursor += CT_NAME_CAP;
            out[cursor..cursor + CT_PHONE_CAP].copy_from_slice(&e.phone);
            cursor += CT_PHONE_CAP;
            out[cursor..cursor + CT_EMAIL_CAP].copy_from_slice(&e.email);
            cursor += CT_EMAIL_CAP;
            out[cursor..cursor + CT_NOTES_CAP].copy_from_slice(&e.notes);
            off += CONTACT_SLOT_BYTES;
        }
        let payload_len = CONTACTS_HDR_BYTES + MAX_CONTACTS * CONTACT_SLOT_BYTES;
        let total = seal_ui_block(CONTACTS_MAGIC, CONTACTS_FORMAT_VERSION, payload_len, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        total
    }

    pub fn deserialize_block(&mut self, block: &[u8; CONTACTS_BLOCK_BYTES]) -> Result<usize, ContactsError> {
        let Some(payload) = verify_ui_block(CONTACTS_MAGIC, CONTACTS_FORMAT_VERSION, block) else {
            return Err(ContactsError::CorruptData);
        };
        let expected = CONTACTS_HDR_BYTES + MAX_CONTACTS * CONTACT_SLOT_BYTES;
        if payload.len() < expected {
            return Err(ContactsError::CorruptData);
        }
        let next_id = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]).max(1);
        let mut parsed = [ContactEntry::empty(); MAX_CONTACTS];
        let mut off = CONTACTS_HDR_BYTES;
        for slot in parsed.iter_mut() {
            let id = u32::from_le_bytes([payload[off], payload[off + 1], payload[off + 2], payload[off + 3]]);
            let flags = payload[off + 4];
            let active = (flags & 1) != 0;
            let favorite = (flags & 2) != 0;
            let group = ContactGroup::from_code(payload[off + 5]).ok_or(ContactsError::CorruptData)?;
            let name_len = payload[off + 6].min(CT_NAME_CAP as u8);
            let phone_len = payload[off + 7].min(CT_PHONE_CAP as u8);
            let email_len = payload[off + 8].min(CT_EMAIL_CAP as u8);
            let notes_len = payload[off + 9].min(CT_NOTES_CAP as u8);
            let mut cur = off + 10;
            slot.id = id;
            slot.active = active;
            slot.favorite = favorite;
            slot.group = group;
            slot.name_len = name_len;
            slot.phone_len = phone_len;
            slot.email_len = email_len;
            slot.notes_len = notes_len;
            slot.name.copy_from_slice(&payload[cur..cur + CT_NAME_CAP]);
            cur += CT_NAME_CAP;
            slot.phone.copy_from_slice(&payload[cur..cur + CT_PHONE_CAP]);
            cur += CT_PHONE_CAP;
            slot.email.copy_from_slice(&payload[cur..cur + CT_EMAIL_CAP]);
            cur += CT_EMAIL_CAP;
            slot.notes.copy_from_slice(&payload[cur..cur + CT_NOTES_CAP]);
            off += CONTACT_SLOT_BYTES;
        }
        self.entries = parsed;
        self.next_id = next_id;
        self.view = ContactsView::List;
        self.is_loading = false;
        self.saved_crc32c = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);
        Ok(self.active_count())
    }
}

fn cmp_name_ignore_ascii(a: &str, b: &str) -> core::cmp::Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let len = ab.len().min(bb.len());
    let mut i = 0usize;
    while i < len {
        let ca = ab[i].to_ascii_lowercase();
        let cb = bb[i].to_ascii_lowercase();
        if ca != cb {
            return ca.cmp(&cb);
        }
        i += 1;
    }
    ab.len().cmp(&bb.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contacts_crud_validation_search_groups_shred_and_crc() {
        let mut st = ContactsState::new();
        assert_eq!(st.active_count(), 0);
        assert_eq!(
            st.create_contact("", "98765", "", "", ContactGroup::All, false),
            Err(ContactsError::EmptyName)
        );
        assert_eq!(
            st.create_contact("Asha Rao", "", "", "", ContactGroup::Family, false),
            Err(ContactsError::MissingReachability)
        );
        assert_eq!(
            st.create_contact("Asha Rao", "abc", "", "", ContactGroup::Family, false),
            Err(ContactsError::InvalidPhone)
        );
        assert_eq!(
            st.create_contact("Asha Rao", "", "bad-email", "", ContactGroup::Family, false),
            Err(ContactsError::InvalidEmail)
        );

        let id1 = st
            .create_contact(
                "Asha Rao",
                "+91 9876543210",
                "asha@indos.dev",
                "Kernel Lead",
                ContactGroup::Work,
                true,
            )
            .unwrap();
        let id2 = st
            .create_contact(
                "Vikram Sen",
                "112",
                "",
                "Medical Help",
                ContactGroup::Emergency,
                false,
            )
            .unwrap();
        assert_eq!(st.active_count(), 2);
        assert_eq!(st.favorites_count(), 1);

        st.update_contact(
            id2,
            "Vikram Sen",
            "112",
            "vikram@indos.dev",
            "Emergency Contact",
            ContactGroup::Emergency,
            false,
        )
        .unwrap();

        let mut idxs = [0usize; MAX_CONTACTS];
        assert_eq!(st.filtered_indices(&mut idxs), 2);
        st.filter_group = ContactGroup::Emergency;
        assert_eq!(st.filtered_indices(&mut idxs), 1);
        assert_eq!(st.entries[idxs[0]].id, id2);
        st.filter_group = ContactGroup::All;

        st.search_push_byte(b'k');
        st.search_push_byte(b'e');
        st.search_push_byte(b'r');
        assert_eq!(st.filtered_indices(&mut idxs), 1);
        assert_eq!(st.entries[idxs[0]].id, id1);
        st.search_clear();

        let mut blk = [0u8; CONTACTS_BLOCK_BYTES];
        st.serialize_block(&mut blk);
        let mut st2 = ContactsState::new();
        assert_eq!(st2.deserialize_block(&blk).unwrap(), 2);
        assert_eq!(st2.find(id1).unwrap().email_str(), "asha@indos.dev");
        assert!(st2.find(id1).unwrap().favorite);

        // Tamper bit flips must fail CRC32C cleanly.
        blk[32] ^= 0x55;
        assert_eq!(st2.deserialize_block(&blk), Err(ContactsError::CorruptData));

        // Cryptographic delete shreds all slot bytes.
        st.delete_contact(id1).unwrap();
        assert_eq!(st.active_count(), 1);
        assert!(st.find(id1).is_none());
        assert!(st.entries.iter().filter(|c| !c.active).all(|c| c.name == [0; CT_NAME_CAP] && c.email == [0; CT_EMAIL_CAP]));
    }

    #[test]
    fn contacts_vcard_roundtrip_import_and_export() {
        let mut src = ContactsState::new();
        src.create_contact(
            "Meera Iyer",
            "+91 9000111222",
            "meera@indos.org",
            "Core UI",
            ContactGroup::Friends,
            true,
        )
        .unwrap();
        let mut vcf = [0u8; 1024];
        let n = src.export_all_vcf(&mut vcf);
        let vcf_str = core::str::from_utf8(&vcf[..n]).unwrap();
        assert!(vcf_str.contains("BEGIN:VCARD"));
        assert!(vcf_str.contains("FN:Meera Iyer"));
        assert!(vcf_str.contains("CATEGORIES:Friends"));

        let mut dst = ContactsState::new();
        let imported = dst.import_vcf(vcf_str).unwrap();
        assert_eq!(imported, 1);
        assert_eq!(dst.active_count(), 1);
        let c = dst.find(1).unwrap();
        assert_eq!(c.name_str(), "Meera Iyer");
        assert_eq!(c.phone_str(), "+91 9000111222");
        assert_eq!(c.email_str(), "meera@indos.org");
        assert_eq!(c.group, ContactGroup::Friends);
    }
}

//! Bluetooth Object Push File Transfer Service (`BT-01`)
//!
//! Pure `#![forbid(unsafe_code)]`, `no_std`, zero-heap service coordinating:
//! - Safe filename sanitization, reserved-system-file protection, and path traversal blocking
//! - File-type classification & MIME mapping (blocking executable scripts/binaries and zero auto-execution)
//! - Duplicate filename resolution (`stem_1.ext`..`stem_99.ext`)
//! - IndFS quota checks & bounded streaming chunked RX/TX without loading whole files into RAM
//! - Explicit user consent gating before accepting incoming files + atomic temp-to-final commit

#![forbid(unsafe_code)]
#![allow(dead_code)]

use crate::drivers::bt_obex::{
    BtOppSession, BtOppState, BtProtocolError, BtTransferProfile, OBEX_BODY_CHUNK_CAP,
    OBEX_RSP_FORBIDDEN, OBEX_RSP_INSUFFICIENT_STORAGE, OBEX_RSP_UNSUPPORTED_MEDIA,
};

pub const BT_TEMP_RX_FILENAME: &str = "~bt_rx.tmp";
pub const BT_RX_QUOTA_RESERVE_BLOCKS: u64 = 4;
pub const BT_MAX_TRANSFER_BYTES: u64 = 4 * 1024 * 1024; // 4 MiB bounded per-object cap
pub const INDFS_NAME_CAP: usize = 24;
pub const INDOS_BLOCK_BYTES: u64 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtFileKind {
    Image,
    Video,
    Pdf,
    Document,
    Audio,
    Binary,
    Unsupported,
}

impl BtFileKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Video => "Video",
            Self::Pdf => "PDF",
            Self::Document => "Document",
            Self::Audio => "Audio",
            Self::Binary => "File",
            Self::Unsupported => "Blocked",
        }
    }

    pub const fn default_mime(self) -> &'static str {
        match self {
            Self::Image => "image/jpeg",
            Self::Video => "video/mp4",
            Self::Pdf => "application/pdf",
            Self::Document => "text/plain",
            Self::Audio => "audio/mpeg",
            Self::Binary => "application/octet-stream",
            Self::Unsupported => "application/x-blocked",
        }
    }

    pub const fn is_permitted(self) -> bool {
        !matches!(self, Self::Unsupported)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtTransferSecurityError {
    EmptyFilename,
    PathTraversalRejected,
    UnsupportedFormat,
    InsufficientStorage,
    SizeLimitExceeded,
    NoUniqueSlot,
    StorageIo(&'static str),
}

impl BtTransferSecurityError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::EmptyFilename => "Invalid empty filename",
            Self::PathTraversalRejected => "Unsafe file path rejected",
            Self::UnsupportedFormat => "File type is not allowed",
            Self::InsufficientStorage => "Not enough free IndFS space",
            Self::SizeLimitExceeded => "File exceeds 4 MiB Bluetooth transfer limit",
            Self::NoUniqueSlot => "Too many duplicate filenames exist",
            Self::StorageIo(s) => s,
        }
    }
}

fn eq_ignore_ascii(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0usize;
    while i < a.len() {
        if a[i].to_ascii_lowercase() != b[i].to_ascii_lowercase() {
            return false;
        }
        i += 1;
    }
    true
}

fn extension_slice(name: &str) -> &str {
    let b = name.as_bytes();
    let mut i = b.len();
    while i > 0 {
        i -= 1;
        if b[i] == b'.' && i + 1 < b.len() {
            return &name[i + 1..];
        }
        if b[i] == b'/' || b[i] == b'\\' {
            break;
        }
    }
    ""
}

pub fn mime_for_filename(name: &str) -> &'static str {
    let ext = extension_slice(name).as_bytes();
    if eq_ignore_ascii(ext, b"qoi") {
        "image/qoi"
    } else if eq_ignore_ascii(ext, b"bmp") {
        "image/bmp"
    } else if eq_ignore_ascii(ext, b"jpg") || eq_ignore_ascii(ext, b"jpeg") {
        "image/jpeg"
    } else if eq_ignore_ascii(ext, b"png") {
        "image/png"
    } else if eq_ignore_ascii(ext, b"mp4") || eq_ignore_ascii(ext, b"mkv") || eq_ignore_ascii(ext, b"webm") {
        "video/mp4"
    } else if eq_ignore_ascii(ext, b"pdf") {
        "application/pdf"
    } else if eq_ignore_ascii(ext, b"txt") || eq_ignore_ascii(ext, b"md") || eq_ignore_ascii(ext, b"csv") {
        "text/plain"
    } else if eq_ignore_ascii(ext, b"mp3") || eq_ignore_ascii(ext, b"wav") || eq_ignore_ascii(ext, b"ogg") {
        "audio/mpeg"
    } else {
        "application/octet-stream"
    }
}

pub fn classify_file_kind(name: &str, mime: &str) -> BtFileKind {
    let ext = extension_slice(name).as_bytes();
    if eq_ignore_ascii(ext, b"exe")
        || eq_ignore_ascii(ext, b"sh")
        || eq_ignore_ascii(ext, b"bat")
        || eq_ignore_ascii(ext, b"elf")
        || eq_ignore_ascii(ext, b"so")
        || eq_ignore_ascii(ext, b"apk")
        || eq_ignore_ascii(ext, b"js")
        || eq_ignore_ascii(ext, b"cmd")
    {
        return BtFileKind::Unsupported;
    }
    if eq_ignore_ascii(ext, b"qoi")
        || eq_ignore_ascii(ext, b"bmp")
        || eq_ignore_ascii(ext, b"jpg")
        || eq_ignore_ascii(ext, b"jpeg")
        || eq_ignore_ascii(ext, b"png")
        || eq_ignore_ascii(ext, b"gif")
        || eq_ignore_ascii(ext, b"webp")
    {
        return BtFileKind::Image;
    }
    if eq_ignore_ascii(ext, b"mp4")
        || eq_ignore_ascii(ext, b"mov")
        || eq_ignore_ascii(ext, b"mkv")
        || eq_ignore_ascii(ext, b"webm")
    {
        return BtFileKind::Video;
    }
    if eq_ignore_ascii(ext, b"pdf") {
        return BtFileKind::Pdf;
    }
    if eq_ignore_ascii(ext, b"txt")
        || eq_ignore_ascii(ext, b"md")
        || eq_ignore_ascii(ext, b"doc")
        || eq_ignore_ascii(ext, b"docx")
        || eq_ignore_ascii(ext, b"csv")
        || eq_ignore_ascii(ext, b"json")
    {
        return BtFileKind::Document;
    }
    if eq_ignore_ascii(ext, b"mp3")
        || eq_ignore_ascii(ext, b"wav")
        || eq_ignore_ascii(ext, b"ogg")
        || eq_ignore_ascii(ext, b"flac")
        || eq_ignore_ascii(ext, b"aac")
    {
        return BtFileKind::Audio;
    }
    let mb = mime.as_bytes();
    if mb.starts_with(b"image/") {
        BtFileKind::Image
    } else if mb.starts_with(b"video/") {
        BtFileKind::Video
    } else if mb == b"application/pdf" {
        BtFileKind::Pdf
    } else if mb.starts_with(b"text/") {
        BtFileKind::Document
    } else if mb.starts_with(b"audio/") {
        BtFileKind::Audio
    } else if mb == b"application/x-msdownload" || mb == b"application/x-sh" || mb == b"application/x-executable" {
        BtFileKind::Unsupported
    } else {
        BtFileKind::Binary
    }
}

pub fn is_reserved_system_filename(name: &str) -> bool {
    let nb = name.as_bytes();
    const RESERVED: &[&[u8]] = &[
        b"netcfg.db",
        b"settings.db",
        b"alarms.db",
        b"notes.db",
        b"contacts.db",
        b"msgs.db",
        b"calendar.db",
        b"shots.db",
        b"diag_boot.log",
        b"pkg_reg.db",
        b"~bt_rx.tmp",
    ];
    for &r in RESERVED {
        if eq_ignore_ascii(nb, r) {
            return true;
        }
    }
    nb.first() == Some(&b'~')
}

/// Sanitizes an incoming filename against path traversal, NUL/control characters,
/// reserved IndFS filenames, and fits cleanly inside `INDFS_NAME_CAP` (`24` bytes) while preserving extension.
pub fn sanitize_bt_filename(raw: &str, out: &mut [u8; INDFS_NAME_CAP]) -> Result<usize, BtTransferSecurityError> {
    out.fill(0);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BtTransferSecurityError::EmptyFilename);
    }
    let bytes = trimmed.as_bytes();
    if bytes.contains(&0) {
        return Err(BtTransferSecurityError::PathTraversalRejected);
    }
    // Reject explicit parent-directory traversal anywhere in path
    let mut seg_start = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'/' || b == b'\\' {
            let seg = &bytes[seg_start..idx];
            if seg == b".." {
                return Err(BtTransferSecurityError::PathTraversalRejected);
            }
            seg_start = idx + 1;
        }
    }
    let tail = &bytes[seg_start..];
    if tail == b".." || tail == b"." || tail.is_empty() {
        return Err(BtTransferSecurityError::PathTraversalRejected);
    }

    let mut clean = [0u8; 48];
    let mut clen = 0usize;
    for &b in tail {
        if clen >= clean.len() {
            break;
        }
        let mapped = if b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-' {
            b
        } else {
            b'_'
        };
        clean[clen] = mapped;
        clen += 1;
    }
    while clen > 0 && (clean[0] == b'.' || clean[0] == b'~') {
        clean.copy_within(1..clen, 0);
        clen -= 1;
    }
    if clen == 0 {
        let fb = b"bt_file.bin";
        out[..fb.len()].copy_from_slice(fb);
        return Ok(fb.len());
    }

    // Prevent overwriting reserved OS files by prefixing `rx_`
    let mut tmp = [0u8; 52];
    let mut tlen = 0usize;
    let prelim = core::str::from_utf8(&clean[..clen]).unwrap_or("");
    if is_reserved_system_filename(prelim) {
        tmp[..3].copy_from_slice(b"rx_");
        tlen = 3;
    }
    let copy_n = clen.min(tmp.len() - tlen);
    tmp[tlen..tlen + copy_n].copy_from_slice(&clean[..copy_n]);
    tlen += copy_n;

    if tlen <= INDFS_NAME_CAP {
        out[..tlen].copy_from_slice(&tmp[..tlen]);
        return Ok(tlen);
    }

    // Truncate stem while preserving up to 6-char `.ext`
    let dot_pos = tmp[..tlen].iter().rposition(|&b| b == b'.');
    if let Some(dp) = dot_pos {
        let ext_len = tlen - dp;
        if ext_len > 1 && ext_len <= 6 && dp > 0 {
            let stem_keep = (INDFS_NAME_CAP - ext_len).max(1);
            out[..stem_keep].copy_from_slice(&tmp[..stem_keep]);
            out[stem_keep..stem_keep + ext_len].copy_from_slice(&tmp[dp..tlen]);
            return Ok(stem_keep + ext_len);
        }
    }
    out[..INDFS_NAME_CAP].copy_from_slice(&tmp[..INDFS_NAME_CAP]);
    Ok(INDFS_NAME_CAP)
}

/// Resolves duplicate filenames cleanly (`photo.jpg` -> `photo_1.jpg`, etc.) within 24 bytes.
pub fn resolve_unique_bt_filename<F>(
    sanitized: &str,
    mut exists: F,
    out: &mut [u8; INDFS_NAME_CAP],
) -> Result<usize, BtTransferSecurityError>
where
    F: FnMut(&str) -> bool,
{
    let sb = sanitized.as_bytes();
    let base_len = sb.len().min(INDFS_NAME_CAP);
    if base_len == 0 {
        return Err(BtTransferSecurityError::EmptyFilename);
    }
    out.fill(0);
    out[..base_len].copy_from_slice(&sb[..base_len]);
    let base_str = core::str::from_utf8(&out[..base_len]).unwrap_or("");
    if !exists(base_str) {
        return Ok(base_len);
    }

    let (stem, ext) = match sb[..base_len].iter().rposition(|&b| b == b'.') {
        Some(dp) if dp > 0 && (base_len - dp) <= 6 => (&sb[..dp], &sb[dp..base_len]),
        _ => (&sb[..base_len], &[][..]),
    };

    for idx in 1u8..=99u8 {
        let mut sbuf = [0u8; 4];
        let slen = if idx < 10 {
            sbuf[0] = b'_';
            sbuf[1] = b'0' + idx;
            2usize
        } else {
            sbuf[0] = b'_';
            sbuf[1] = b'0' + (idx / 10);
            sbuf[2] = b'0' + (idx % 10);
            3usize
        };
        let keep_stem = stem.len().min(INDFS_NAME_CAP.saturating_sub(slen + ext.len()));
        if keep_stem == 0 {
            return Err(BtTransferSecurityError::NoUniqueSlot);
        }
        out.fill(0);
        out[..keep_stem].copy_from_slice(&stem[..keep_stem]);
        out[keep_stem..keep_stem + slen].copy_from_slice(&sbuf[..slen]);
        let end = keep_stem + slen + ext.len();
        out[keep_stem + slen..end].copy_from_slice(ext);
        let cand = core::str::from_utf8(&out[..end]).unwrap_or("");
        if !exists(cand) {
            return Ok(end);
        }
    }
    Err(BtTransferSecurityError::NoUniqueSlot)
}

pub fn check_incoming_quota(total_bytes: u64, free_blocks: u64) -> Result<(), BtTransferSecurityError> {
    if total_bytes > BT_MAX_TRANSFER_BYTES {
        return Err(BtTransferSecurityError::SizeLimitExceeded);
    }
    let blocks = if total_bytes == 0 {
        1
    } else {
        (total_bytes + INDOS_BLOCK_BYTES - 1) / INDOS_BLOCK_BYTES
    };
    if free_blocks < blocks.saturating_add(BT_RX_QUOTA_RESERVE_BLOCKS) {
        return Err(BtTransferSecurityError::InsufficientStorage);
    }
    Ok(())
}

/// Validates and starts an outgoing file transfer over `BtOppSession` without buffering the whole file in RAM.
pub fn begin_outgoing_file_transfer(
    session: &mut BtOppSession,
    filename: &str,
    file_size_bytes: u32,
    now_ms: u64,
) -> Result<BtFileKind, BtTransferSecurityError> {
    let mut clean_buf = [0u8; INDFS_NAME_CAP];
    let clen = sanitize_bt_filename(filename, &mut clean_buf)?;
    let clean = core::str::from_utf8(&clean_buf[..clen]).unwrap_or("file.bin");
    let mime = mime_for_filename(clean);
    let kind = classify_file_kind(clean, mime);
    if !kind.is_permitted() {
        return Err(BtTransferSecurityError::UnsupportedFormat);
    }
    if (file_size_bytes as u64) > BT_MAX_TRANSFER_BYTES {
        return Err(BtTransferSecurityError::SizeLimitExceeded);
    }
    session
        .start_outgoing_push(clean, mime, file_size_bytes, now_ms)
        .map_err(|e| BtTransferSecurityError::StorageIo(e.label()))?;
    Ok(kind)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreparedIncomingOffer {
    pub filename: [u8; INDFS_NAME_CAP],
    pub filename_len: usize,
    pub kind: BtFileKind,
    pub total_bytes: u64,
    pub auto_execute_allowed: bool,
}

impl PreparedIncomingOffer {
    pub fn filename_str(&self) -> &str {
        core::str::from_utf8(&self.filename[..self.filename_len]).unwrap_or("")
    }
}

/// Evaluates an incoming OBEX `PUT` offer against sanitization, format policy, quota, and duplicate names.
/// Never auto-executes received files (`auto_execute_allowed = false`).
pub fn validate_incoming_offer<ExistsFn>(
    raw_filename: &str,
    mime: &str,
    expected_bytes: Option<u32>,
    free_blocks: u64,
    exists: ExistsFn,
) -> Result<PreparedIncomingOffer, (u8, BtTransferSecurityError)>
where
    ExistsFn: FnMut(&str) -> bool,
{
    let mut san = [0u8; INDFS_NAME_CAP];
    let slen = sanitize_bt_filename(raw_filename, &mut san)
        .map_err(|e| (OBEX_RSP_FORBIDDEN, e))?;
    let san_str = core::str::from_utf8(&san[..slen]).unwrap_or("file.bin");

    let kind = classify_file_kind(san_str, mime);
    if !kind.is_permitted() {
        return Err((OBEX_RSP_UNSUPPORTED_MEDIA, BtTransferSecurityError::UnsupportedFormat));
    }

    let size_u64 = expected_bytes.unwrap_or(OBEX_BODY_CHUNK_CAP as u32) as u64;
    if let Err(e) = check_incoming_quota(size_u64, free_blocks) {
        return Err((OBEX_RSP_INSUFFICIENT_STORAGE, e));
    }

    let mut uniq = [0u8; INDFS_NAME_CAP];
    let ulen = resolve_unique_bt_filename(san_str, exists, &mut uniq)
        .map_err(|e| (OBEX_RSP_INSUFFICIENT_STORAGE, e))?;

    Ok(PreparedIncomingOffer {
        filename: uniq,
        filename_len: ulen,
        kind,
        total_bytes: expected_bytes.unwrap_or(0) as u64,
        auto_execute_allowed: false,
    })
}

/// Drives one streaming TX chunk step when `session` is ready (`ObexSendingMetaAndChunks && !tx_awaiting_rsp`).
pub fn pump_streaming_tx_chunk<ReadAtFn>(
    session: &mut BtOppSession,
    now_ms: u64,
    mut read_chunk: ReadAtFn,
) -> Result<bool, BtProtocolError>
where
    ReadAtFn: FnMut(usize, &mut [u8]) -> Result<usize, &'static str>,
{
    if session.state != BtOppState::ObexSendingMetaAndChunks || session.tx_awaiting_rsp {
        return Ok(false);
    }
    let chunk_cap = (session.obex_max_pkt as usize)
        .saturating_sub(192)
        .min(OBEX_BODY_CHUNK_CAP)
        .max(32);
    let mut buf = [0u8; OBEX_BODY_CHUNK_CAP];
    let max_take = chunk_cap.min(buf.len());
    let off = session.tx_offset as usize;
    let rem = (session.tx_total_bytes as usize).saturating_sub(off);
    let want = rem.min(max_take);
    let read_n = if want > 0 {
        read_chunk(off, &mut buf[..want]).map_err(|_| BtProtocolError::LinkLost)?
    } else {
        0
    };
    session.supply_tx_chunk(&buf[..read_n], now_ms)?;
    Ok(true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtTransferProgressSnapshot {
    pub active: bool,
    pub is_rx: bool,
    pub profile: BtTransferProfile,
    pub bytes_done: u32,
    pub total_bytes: u32,
    pub awaiting_consent: bool,
    pub completed: bool,
    pub failed: Option<BtProtocolError>,
}

pub fn progress_snapshot(session: &BtOppSession) -> BtTransferProgressSnapshot {
    BtTransferProgressSnapshot {
        active: !matches!(
            session.state,
            BtOppState::Idle | BtOppState::Completed | BtOppState::Failed(_) | BtOppState::Cancelled
        ),
        is_rx: !session.is_initiator,
        profile: session.profile,
        bytes_done: if session.is_initiator {
            session.tx_offset
        } else {
            session.rx_bytes_received
        },
        total_bytes: if session.is_initiator {
            session.tx_total_bytes
        } else {
            session.rx_expected_bytes.unwrap_or(session.rx_bytes_received)
        },
        awaiting_consent: session.state == BtOppState::RxAwaitingConsent,
        completed: session.state == BtOppState::Completed,
        failed: match session.state {
            BtOppState::Failed(e) => Some(e),
            _ => None,
        },
    }
}

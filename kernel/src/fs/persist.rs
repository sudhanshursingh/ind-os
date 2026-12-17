//! Durable App & System Persistence Bridge over IndFS (`SP-75` / P0 Persistent OS)
//!
//! Connects QEMU `VirtioMmioBlk` (or any `BlockDevice`) -> `Fsck` crash recovery ->
//! `IndFs` WAL (`INV-FS-001/002`) -> `SystemSettingsStore`, `CalendarState`, `NotesAppState`,
//! and `PersistentBootMeta` across real emulator shutdowns and restarts.
//!
//! Honest hardware boundary: when no writable block device is present (e.g. Moto G60 while
//! physical UFS flash writes remain disabled by `Rule N-06` / `INV-UFS-JRN-003`, or QEMU
//! launched without `--disk`), keeps `PersistencePosture::RamOnlyGuarded` cleanly.

use alloc::boxed::Box;

use crate::fs::block::{BlockDevice, BLOCK_SIZE};
use crate::fs::fsck::{Fsck, FsckReport};
use crate::fs::indfs::{IndFs, IndFsDirEntry, IndFsFileStat, Superblock, DEFAULT_DIR_PERMS, DEFAULT_FILE_PERMS, SUPERBLOCK_BLOCK_NUM};
use crate::sync::{LockRank, Spinlock};
use crate::ui::alarm::ALARMS_BLOCK_BYTES;
use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};
use crate::ui::calendar::CAL_BLOCK_BYTES;
use crate::ui::camera::CAM_BLOCK_BYTES;
use crate::ui::connectivity::{deserialize_netcfg_block, serialize_netcfg_block, NETCFG_BLOCK_BYTES};
use crate::ui::contacts::CONTACTS_BLOCK_BYTES;
use crate::ui::location::LOC_BLOCK_BYTES;
use crate::ui::messages::MSGS_BLOCK_BYTES;
use crate::ui::music::MUSIC_BLOCK_BYTES;
use crate::ui::notifications::AisSafetyMode;
use crate::ui::phone::CALLS_BLOCK_BYTES;
use crate::ui::screenshot::SHOTS_BLOCK_BYTES;
use crate::ui::settings_store::{ConsentScope, PersistencePosture, SETTINGS_BLOCK_BYTES};
use crate::ui::shell::{
    IndosShellState, PERSIST_DIRTY_ALARMS, PERSIST_DIRTY_ALL, PERSIST_DIRTY_CALENDAR,
    PERSIST_DIRTY_CALLS, PERSIST_DIRTY_CAMERA, PERSIST_DIRTY_CLOCK, PERSIST_DIRTY_CONTACTS,
    PERSIST_DIRTY_LOCATION, PERSIST_DIRTY_MSGS, PERSIST_DIRTY_MUSIC, PERSIST_DIRTY_NETCFG,
    PERSIST_DIRTY_NOTES, PERSIST_DIRTY_SCREENSHOTS, PERSIST_DIRTY_SETTINGS, PERSIST_DIRTY_STORE,
};
use crate::ui::store::STORE_BLOCK_BYTES;

pub const FILE_BOOTMETA: &str = "bootmeta.db";
pub const FILE_SETTINGS: &str = "settings.db";
pub const FILE_CALENDAR: &str = "calendar.db";
pub const FILE_NOTES: &str = "notes.db";
pub const FILE_CONTACTS: &str = "contacts.db";
pub const FILE_NETCFG: &str = "netcfg.db";
pub const FILE_ALARMS: &str = "alarms.db";
pub const FILE_SHOTS: &str = "shots.db";
pub const FILE_LOC: &str = "loc.db";
pub const FILE_MUSIC: &str = "music.db";
pub const FILE_CALLS: &str = "calls.db";
pub const FILE_MSGS: &str = "msgs.db";
pub const FILE_STORE: &str = "store.db";
pub const FILE_CAMERA: &str = "camera.db";
pub const FILE_DIAG_LOG: &str = "diag_log.bin";

const DIAG_LOG_MAGIC: [u8; 4] = *b"IDLG";
const DIAG_LOG_VERSION: u32 = 1;
const DIAG_LOG_HDR_BYTES: usize = 36;

const BOOTMETA_MAGIC: [u8; 4] = *b"IBMT";
const BOOTMETA_VERSION: u32 = 1;
const BOOTMETA_PAYLOAD_LEN: usize = 44;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersistentBootMeta {
    pub boot_count: u64,
    pub last_boot_utc_sec: i64,
    pub has_manual_clock: bool,
    pub manual_epoch_sec: i64,
    pub calendar_crc: u32,
    pub notes_crc: u32,
    pub contacts_crc: u32,
    pub netcfg_crc: u32,
    pub settings_fnv: u64,
}

impl PersistentBootMeta {
    pub const fn empty() -> Self {
        Self {
            boot_count: 0,
            last_boot_utc_sec: 0,
            has_manual_clock: false,
            manual_epoch_sec: 0,
            calendar_crc: 0,
            notes_crc: 0,
            contacts_crc: 0,
            netcfg_crc: 0,
            settings_fnv: 0,
        }
    }

    pub fn serialize_block(&self, out: &mut [u8; BLOCK_SIZE]) -> usize {
        out.fill(0);
        let p = UI_BLOCK_HDR_LEN;
        out[p..p + 8].copy_from_slice(&self.boot_count.to_le_bytes());
        out[p + 8..p + 16].copy_from_slice(&self.last_boot_utc_sec.to_le_bytes());
        out[p + 16..p + 24].copy_from_slice(&self.manual_epoch_sec.to_le_bytes());
        out[p + 24..p + 28].copy_from_slice(&self.calendar_crc.to_le_bytes());
        out[p + 28..p + 32].copy_from_slice(&self.notes_crc.to_le_bytes());
        out[p + 32] = self.has_manual_clock as u8;
        out[p + 36..p + 40].copy_from_slice(&self.contacts_crc.to_le_bytes());
        out[p + 40..p + 44].copy_from_slice(&self.netcfg_crc.to_le_bytes());
        seal_ui_block(BOOTMETA_MAGIC, BOOTMETA_VERSION, BOOTMETA_PAYLOAD_LEN, out)
    }

    pub fn deserialize_block(block: &[u8; BLOCK_SIZE]) -> Result<Self, &'static str> {
        let p = verify_ui_block(BOOTMETA_MAGIC, BOOTMETA_VERSION, block)
            .ok_or("EIO: Corrupt bootmeta CRC32C or magic")?;
        if p.len() < 36 {
            return Err("EINVAL: Truncated bootmeta block");
        }
        let contacts_crc = if p.len() >= 40 {
            u32::from_le_bytes([p[36], p[37], p[38], p[39]])
        } else {
            0
        };
        let netcfg_crc = if p.len() >= 44 {
            u32::from_le_bytes([p[40], p[41], p[42], p[43]])
        } else {
            0
        };
        Ok(Self {
            boot_count: u64::from_le_bytes([p[0], p[1], p[2], p[3], p[4], p[5], p[6], p[7]]),
            last_boot_utc_sec: i64::from_le_bytes([p[8], p[9], p[10], p[11], p[12], p[13], p[14], p[15]]),
            manual_epoch_sec: i64::from_le_bytes([p[16], p[17], p[18], p[19], p[20], p[21], p[22], p[23]]),
            calendar_crc: u32::from_le_bytes([p[24], p[25], p[26], p[27]]),
            notes_crc: u32::from_le_bytes([p[28], p[29], p[30], p[31]]),
            has_manual_clock: p[32] != 0,
            contacts_crc,
            netcfg_crc,
            settings_fnv: 0,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PersistentBootReport {
    pub disk_present: bool,
    pub mounted_existing: bool,
    pub formatted_fresh: bool,
    pub fsck_replayed: usize,
    pub fsck_discarded: usize,
    pub capacity_blocks: u64,
    pub boot_count: u64,
    pub loaded_settings: bool,
    pub loaded_calendar_events: usize,
    pub loaded_notes: bool,
    pub loaded_contacts: usize,
    pub loaded_wifi_profiles: usize,
    pub loaded_bt_devices: usize,
    pub loaded_alarms: usize,
    pub loaded_screenshots: usize,
    pub loaded_location: bool,
    pub loaded_manual_clock: bool,
}

impl PersistentBootReport {
    pub const fn unavailable() -> Self {
        Self {
            disk_present: false,
            mounted_existing: false,
            formatted_fresh: false,
            fsck_replayed: 0,
            fsck_discarded: 0,
            capacity_blocks: 0,
            boot_count: 0,
            loaded_settings: false,
            loaded_calendar_events: 0,
            loaded_notes: false,
            loaded_contacts: 0,
            loaded_wifi_profiles: 0,
            loaded_bt_devices: 0,
            loaded_alarms: 0,
            loaded_screenshots: 0,
            loaded_location: false,
            loaded_manual_clock: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PersistentFlushReport {
    pub wrote_settings: bool,
    pub wrote_calendar: bool,
    pub wrote_notes: bool,
    pub wrote_contacts: bool,
    pub wrote_netcfg: bool,
    pub wrote_alarms: bool,
    pub wrote_screenshots: bool,
    pub wrote_location: bool,
    pub wrote_bootmeta: bool,
    pub boot_count: u64,
    pub calendar_crc: u32,
    pub notes_crc: u32,
    pub contacts_crc: u32,
    pub netcfg_crc: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersistFailureReason {
    None,
    NotAttempted,
    UfsInitFailed,
    VirtioMissing,
    IndFsMountOrFormatFailed,
    ReadOnlyMedium,
    OutOfBlocks,
    InodeTableFull,
    IoError,
}

#[derive(Clone, Copy, Debug)]
pub struct PersistStorageHealth {
    pub mounted: bool,
    pub backend: &'static str,
    pub read_only: bool,
    pub total_blocks: u64,
    pub free_blocks: u64,
    pub total_inodes: u32,
    pub free_inodes: u32,
    pub failure_reason: PersistFailureReason,
    pub last_error: Option<&'static str>,
}

impl PersistStorageHealth {
    pub const fn unmounted() -> Self {
        Self {
            mounted: false,
            backend: "None",
            read_only: true,
            total_blocks: 0,
            free_blocks: 0,
            total_inodes: 0,
            free_inodes: 0,
            failure_reason: PersistFailureReason::NotAttempted,
            last_error: None,
        }
    }
}

struct PersistMountState {
    indfs: Box<IndFs>,
    meta: PersistentBootMeta,
    restored_existing: bool,
    sim_dev: Option<Box<crate::fs::block::SimBlockDevice>>,
}

static PERSIST_MOUNT: Spinlock<Option<PersistMountState>> =
    Spinlock::new_ranked(None, LockRank::Filesystem, false);
static PERSIST_HEALTH: Spinlock<PersistStorageHealth> =
    Spinlock::new(PersistStorageHealth::unmounted());

pub fn persist_health() -> PersistStorageHealth {
    *PERSIST_HEALTH.lock()
}

fn update_health_from_mount(indfs: &IndFs, backend: &'static str, read_only: bool) {
    let mut h = PERSIST_HEALTH.lock();
    h.mounted = true;
    h.backend = backend;
    h.read_only = read_only;
    h.total_blocks = indfs.sb.total_blocks;
    h.free_blocks = indfs.sb.free_blocks;
    h.total_inodes = indfs.sb.total_inodes;
    h.free_inodes = indfs.sb.free_inodes;
    h.failure_reason = PersistFailureReason::None;
    h.last_error = None;
}

fn record_health_failure(backend: &'static str, reason: PersistFailureReason, err: &'static str) {
    let mut h = PERSIST_HEALTH.lock();
    h.mounted = false;
    h.backend = backend;
    h.read_only = true;
    h.failure_reason = reason;
    h.last_error = Some(err);
}

fn read_named_block<D: BlockDevice + ?Sized>(
    indfs: &IndFs,
    dev: &D,
    name: &str,
    out: &mut [u8; BLOCK_SIZE],
) -> Result<bool, &'static str> {
    let Some(ino) = indfs.find_file(name) else {
        return Ok(false);
    };
    out.fill(0);
    let n = indfs.read_file(dev, ino, 0, out)?;
    Ok(n > 0)
}

/// Core generic initialization/recovery/load path against any `BlockDevice`.
pub fn boot_init_and_load_on<D: BlockDevice + ?Sized>(
    dev: &mut D,
    ui: &mut IndosShellState,
    now_utc_sec: i64,
    now_mono_ms: u64,
) -> Result<(Box<IndFs>, PersistentBootMeta, PersistentBootReport), &'static str> {
    let cap_blocks = dev.block_count();
    let mut sb_buf = Box::new([0u8; BLOCK_SIZE]);
    dev.read_block(SUPERBLOCK_BLOCK_NUM, &mut sb_buf)?;

    let mut report = PersistentBootReport::unavailable();
    report.disk_present = true;
    report.capacity_blocks = cap_blocks;

    let mut indfs = if Superblock::deserialize(&sb_buf).is_ok() {
        let fsck: FsckReport = Fsck::check_and_recover(dev)?;
        report.fsck_replayed = fsck.replayed_transactions;
        report.fsck_discarded = fsck.discarded_transactions;
        report.mounted_existing = true;
        Box::new(IndFs::mount(dev)?)
    } else {
        report.formatted_fresh = true;
        Box::new(IndFs::format(dev)?)
    };

    let mut blk = Box::new([0u8; BLOCK_SIZE]);
    let mut meta = if read_named_block(&indfs, dev, FILE_BOOTMETA, &mut blk)? {
        PersistentBootMeta::deserialize_block(&blk)?
    } else {
        PersistentBootMeta::empty()
    };

    meta.boot_count = meta.boot_count.saturating_add(1);
    meta.last_boot_utc_sec = now_utc_sec;
    report.boot_count = meta.boot_count;

    if read_named_block(&indfs, dev, FILE_SETTINGS, &mut blk)? {
        let s_blk: &[u8; SETTINGS_BLOCK_BYTES] = &*blk;
        if ui.settings.deserialize_block(s_blk).is_ok() {
            report.loaded_settings = true;
            if !ui.settings.is_consent_granted(ConsentScope::AisAdvisory) {
                ui.notifications.ais_mode = AisSafetyMode::Killed;
            }
        }
    }

    if read_named_block(&indfs, dev, FILE_CALENDAR, &mut blk)? {
        let c_blk: &[u8; CAL_BLOCK_BYTES] = &*blk;
        if let Ok(cnt) = ui.calendar.deserialize_block(c_blk) {
            report.loaded_calendar_events = cnt;
            meta.calendar_crc = ui.calendar.saved_crc32c;
        }
    }

    if read_named_block(&indfs, dev, FILE_NOTES, &mut blk)? {
        if ui.runtime.notes.deserialize_block(&*blk).is_ok() {
            report.loaded_notes = true;
            meta.notes_crc = ui.runtime.notes.active().current_crc32c();
        }
    }

    if read_named_block(&indfs, dev, FILE_CONTACTS, &mut blk)? {
        let ct_blk: &[u8; CONTACTS_BLOCK_BYTES] = &*blk;
        if let Ok(cnt) = ui.contacts.deserialize_block(ct_blk) {
            report.loaded_contacts = cnt;
            meta.contacts_crc = ui.contacts.saved_crc32c;
        }
    }

    if read_named_block(&indfs, dev, FILE_NETCFG, &mut blk)? {
        let nc_blk: &[u8; NETCFG_BLOCK_BYTES] = &*blk;
        if let Ok((w_cnt, bt_cnt)) = deserialize_netcfg_block(&mut ui.wifi, &mut ui.bluetooth, nc_blk) {
            report.loaded_wifi_profiles = w_cnt;
            report.loaded_bt_devices = bt_cnt;
            meta.netcfg_crc = ui.wifi.saved_crc32c;
        }
    }

    if read_named_block(&indfs, dev, FILE_ALARMS, &mut blk)? {
        let alm_blk: &[u8; ALARMS_BLOCK_BYTES] = &*blk;
        if let Ok(a_cnt) = ui.alarms.deserialize_block(alm_blk) {
            report.loaded_alarms = a_cnt;
        }
    }

    if read_named_block(&indfs, dev, FILE_SHOTS, &mut blk)? {
        let sh_blk: &[u8; SHOTS_BLOCK_BYTES] = &*blk;
        if let Ok(s_cnt) = ui.screenshots.deserialize_block(sh_blk) {
            report.loaded_screenshots = s_cnt;
        }
    }

    if read_named_block(&indfs, dev, FILE_LOC, &mut blk)? {
        let loc_blk: &[u8; LOC_BLOCK_BYTES] = &*blk;
        if ui.location.deserialize_block(loc_blk).is_ok() {
            report.loaded_location = true;
        }
    }

    if read_named_block(&indfs, dev, FILE_MUSIC, &mut blk)? {
        let m_blk: &[u8; MUSIC_BLOCK_BYTES] = &*blk;
        let _ = ui.music.deserialize_block(m_blk);
    }
    if read_named_block(&indfs, dev, FILE_CALLS, &mut blk)? {
        let c_blk: &[u8; CALLS_BLOCK_BYTES] = &*blk;
        let _ = ui.phone.deserialize_block(c_blk);
    }
    if read_named_block(&indfs, dev, FILE_MSGS, &mut blk)? {
        let ms_blk: &[u8; MSGS_BLOCK_BYTES] = &*blk;
        let _ = ui.messages.deserialize_block(ms_blk);
    }
    if read_named_block(&indfs, dev, FILE_STORE, &mut blk)? {
        let st_blk: &[u8; STORE_BLOCK_BYTES] = &*blk;
        let _ = ui.store.deserialize_block(st_blk);
    }
    if read_named_block(&indfs, dev, FILE_CAMERA, &mut blk)? {
        let cam_blk: &[u8; CAM_BLOCK_BYTES] = &*blk;
        let _ = ui.camera.deserialize_block(cam_blk);
    }

    if meta.has_manual_clock {
        ui.manual_epoch_override = Some((meta.manual_epoch_sec, now_mono_ms));
        report.loaded_manual_clock = true;
    }

    ui.settings.set_persistence_posture(PersistencePosture::IndFsPersistent);
    ui.persisted_boot_count = meta.boot_count;
    ui.persist_dirty_flags = 0;

    // Seed initial baseline files on a freshly formatted disk or update incremented boot counter.
    meta.settings_fnv = ui.settings.checksum();
    if report.formatted_fresh {
        ui.settings.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_SETTINGS, &*blk)?;
        ui.calendar.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_CALENDAR, &*blk)?;
        meta.calendar_crc = ui.calendar.saved_crc32c;
        ui.runtime.notes.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_NOTES, &*blk)?;
        meta.notes_crc = ui.runtime.notes.active().current_crc32c();
        ui.contacts.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_CONTACTS, &*blk)?;
        meta.contacts_crc = ui.contacts.saved_crc32c;
        serialize_netcfg_block(&mut ui.wifi, &mut ui.bluetooth, &mut *blk);
        indfs.write_named_block(dev, FILE_NETCFG, &*blk)?;
        meta.netcfg_crc = ui.wifi.saved_crc32c;
        ui.alarms.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_ALARMS, &*blk)?;
        ui.screenshots.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_SHOTS, &*blk)?;
        ui.location.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_LOC, &*blk)?;
        ui.music.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_MUSIC, &*blk)?;
        ui.phone.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_CALLS, &*blk)?;
        ui.messages.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_MSGS, &*blk)?;
        ui.store.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_STORE, &*blk)?;
        ui.camera.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_CAMERA, &*blk)?;
    }

    meta.serialize_block(&mut *blk);
    indfs.write_named_block(dev, FILE_BOOTMETA, &*blk)?;
    indfs.sync_clean(dev)?;

    Ok((indfs, meta, report))
}

/// Core generic flush path persisting dirty UI/system blobs cleanly through IndFS WAL + flush.
pub fn flush_state_on<D: BlockDevice + ?Sized>(
    indfs: &mut IndFs,
    dev: &mut D,
    meta: &mut PersistentBootMeta,
    ui: &mut IndosShellState,
    force_all: bool,
) -> Result<PersistentFlushReport, &'static str> {
    let flags = if force_all {
        PERSIST_DIRTY_ALL
    } else {
        ui.persist_dirty_flags
    };

    let mut blk = Box::new([0u8; BLOCK_SIZE]);
    let mut rep = PersistentFlushReport {
        wrote_settings: false,
        wrote_calendar: false,
        wrote_notes: false,
        wrote_contacts: false,
        wrote_netcfg: false,
        wrote_alarms: false,
        wrote_screenshots: false,
        wrote_location: false,
        wrote_bootmeta: false,
        boot_count: meta.boot_count,
        calendar_crc: meta.calendar_crc,
        notes_crc: meta.notes_crc,
        contacts_crc: meta.contacts_crc,
        netcfg_crc: meta.netcfg_crc,
    };

    if (flags & PERSIST_DIRTY_SETTINGS) != 0 {
        ui.settings.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_SETTINGS, &*blk)?;
        meta.settings_fnv = ui.settings.checksum();
        rep.wrote_settings = true;
    }

    if (flags & PERSIST_DIRTY_CALENDAR) != 0 {
        ui.calendar.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_CALENDAR, &*blk)?;
        meta.calendar_crc = ui.calendar.saved_crc32c;
        rep.calendar_crc = meta.calendar_crc;
        rep.wrote_calendar = true;
    }

    if (flags & PERSIST_DIRTY_NOTES) != 0 {
        ui.runtime.notes.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_NOTES, &*blk)?;
        meta.notes_crc = ui.runtime.notes.active().current_crc32c();
        rep.notes_crc = meta.notes_crc;
        rep.wrote_notes = true;
    }

    if (flags & PERSIST_DIRTY_CONTACTS) != 0 {
        ui.contacts.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_CONTACTS, &*blk)?;
        meta.contacts_crc = ui.contacts.saved_crc32c;
        rep.contacts_crc = meta.contacts_crc;
        rep.wrote_contacts = true;
    }

    if (flags & PERSIST_DIRTY_NETCFG) != 0 {
        serialize_netcfg_block(&mut ui.wifi, &mut ui.bluetooth, &mut *blk);
        indfs.write_named_block(dev, FILE_NETCFG, &*blk)?;
        meta.netcfg_crc = ui.wifi.saved_crc32c;
        rep.netcfg_crc = meta.netcfg_crc;
        rep.wrote_netcfg = true;
    }

    if (flags & PERSIST_DIRTY_ALARMS) != 0 {
        ui.alarms.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_ALARMS, &*blk)?;
        rep.wrote_alarms = true;
    }

    if (flags & PERSIST_DIRTY_SCREENSHOTS) != 0 {
        ui.screenshots.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_SHOTS, &*blk)?;
        rep.wrote_screenshots = true;
    }

    if (flags & PERSIST_DIRTY_LOCATION) != 0 {
        ui.location.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_LOC, &*blk)?;
        rep.wrote_location = true;
    }
    if (flags & PERSIST_DIRTY_MUSIC) != 0 {
        ui.music.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_MUSIC, &*blk)?;
    }
    if (flags & PERSIST_DIRTY_CALLS) != 0 {
        ui.phone.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_CALLS, &*blk)?;
    }
    if (flags & PERSIST_DIRTY_MSGS) != 0 {
        ui.messages.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_MSGS, &*blk)?;
    }
    if (flags & PERSIST_DIRTY_STORE) != 0 {
        ui.store.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_STORE, &*blk)?;
    }
    if (flags & PERSIST_DIRTY_CAMERA) != 0 {
        ui.camera.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_CAMERA, &*blk)?;
    }

    if (flags & PERSIST_DIRTY_CLOCK) != 0 {
        if let Some((base_utc, _)) = ui.manual_epoch_override {
            meta.has_manual_clock = true;
            meta.manual_epoch_sec = base_utc;
        } else {
            meta.has_manual_clock = false;
            meta.manual_epoch_sec = 0;
        }
    }

    if flags != 0 {
        meta.serialize_block(&mut *blk);
        indfs.write_named_block(dev, FILE_BOOTMETA, &*blk)?;
        rep.wrote_bootmeta = true;
    }

    indfs.sync_clean(dev)?;
    ui.persist_dirty_flags = 0;
    ui.persist_save_seq = ui.persist_save_seq.saturating_add(1);
    Ok(rep)
}

#[inline]
fn uses_hanoip_ufs_persist() -> bool {
    cfg!(not(test)) && option_env!("INDK_PLATFORM") == Some("hanoip")
}

/// Initializes native persistent storage (Moto G60 UFS partition on `hanoip`, VirtIO-MMIO on QEMU),
/// recovers/mounts IndFS, and loads saved OS/app state.
pub fn mount_and_restore(
    ui: &mut IndosShellState,
    now_utc_sec: i64,
    now_mono_ms: u64,
) -> PersistentBootReport {
    // Drop any previous mount state without co-holding locks alongside the block device mutex.
    let _ = PERSIST_MOUNT.lock().take();

    let (backend_label, res) = if uses_hanoip_ufs_persist() {
        #[cfg(not(test))]
        {
            let mut ufs_dev = crate::hal::platform::ufs_hanoip::UFS_HANOIP_PERSIST_DEVICE.lock();
            if let Err(e) = ufs_dev.init_persistent_hanoip() {
                let err_s = e.as_errno_str();
                record_health_failure("UFS-Hanoip", PersistFailureReason::UfsInitFailed, err_s);
                ui.settings.set_persistence_posture(PersistencePosture::RamOnlyGuarded);
                ui.persisted_boot_count = 0;
                return PersistentBootReport::unavailable();
            }
            ("UFS-Hanoip", boot_init_and_load_on(&mut *ufs_dev, ui, now_utc_sec, now_mono_ms))
        }
        #[cfg(test)]
        {
            ("Test", Err("ENODEV: Test mode uses explicit BlockDevice"))
        }
    } else {
        if let Err(e) = crate::drivers::virtio_blk::init_virtio_blk() {
            record_health_failure("VirtIO-Blk", PersistFailureReason::VirtioMissing, e);
            ui.settings.set_persistence_posture(PersistencePosture::RamOnlyGuarded);
            ui.persisted_boot_count = 0;
            return PersistentBootReport::unavailable();
        }
        let mut dev = crate::drivers::virtio_blk::VIRTIO_BLK_DEVICE.lock();
        ("VirtIO-Blk", boot_init_and_load_on(&mut *dev, ui, now_utc_sec, now_mono_ms))
    };

    match res {
        Ok((indfs, meta, rep)) => {
            update_health_from_mount(&indfs, backend_label, false);
            *PERSIST_MOUNT.lock() = Some(PersistMountState {
                indfs,
                meta,
                restored_existing: rep.mounted_existing,
                sim_dev: None,
            });
            ui.security_baseline_synced = false;
            if rep.loaded_settings {
                let mut baseline = (ui.security_hooks.sync_baseline)(
                    ui.settings.is_consent_granted(ConsentScope::TouchInput),
                    ui.settings.is_consent_granted(ConsentScope::DisplayOverlay),
                    ui.settings.is_consent_granted(ConsentScope::AisAdvisory),
                    ui.settings.is_consent_granted(ConsentScope::DevDiagnostics),
                    ui.notifications.ais_mode,
                    ui.clock_sec,
                );
                let mut all_synced = !baseline.broker_active || baseline.applied;
                for scope in ConsentScope::ALL {
                    let granted = ui.settings.is_consent_granted(scope);
                    let step = (ui.security_hooks.sync_consent)(
                        scope,
                        granted,
                        ui.notifications.ais_mode,
                        ui.clock_sec,
                    );
                    if step.broker_active && !step.applied {
                        all_synced = false;
                    }
                    baseline = step;
                }
                if all_synced && baseline.broker_active && baseline.applied {
                    ui.notifications.ais_mode = baseline.effective_ais_mode;
                    if let Some(seq) = baseline.audit_seq {
                        ui.last_audit_seq = Some(seq);
                    }
                }
                ui.security_baseline_synced = all_synced;
            } else {
                ui.sync_security_baseline();
            }
            crate::time::set_tz_and_format(
                ui.settings.timezone().offset_sec(),
                ui.settings.clock_24h(),
            );
            rep
        }
        Err(err_s) => {
            record_health_failure(
                backend_label,
                PersistFailureReason::IndFsMountOrFormatFailed,
                err_s,
            );
            ui.settings.set_persistence_posture(PersistencePosture::RamOnlyGuarded);
            PersistentBootReport::unavailable()
        }
    }
}

/// Flushes dirty/all shell state to the active VirtIO IndFS backend (no-op when RAM-only).
pub fn flush_if_persistent(
    ui: &mut IndosShellState,
    force_all: bool,
) -> Result<PersistentFlushReport, &'static str> {
    if !force_all && ui.persist_dirty_flags == 0 {
        let meta = PERSIST_MOUNT
            .lock()
            .as_ref()
            .map(|m| m.meta)
            .ok_or("ENODEV: Persistent storage unavailable")?;
        return Ok(PersistentFlushReport {
            wrote_settings: false,
            wrote_calendar: false,
            wrote_notes: false,
            wrote_contacts: false,
            wrote_netcfg: false,
            wrote_alarms: false,
            wrote_screenshots: false,
            wrote_location: false,
            wrote_bootmeta: false,
            boot_count: meta.boot_count,
            calendar_crc: meta.calendar_crc,
            notes_crc: meta.notes_crc,
            contacts_crc: meta.contacts_crc,
            netcfg_crc: meta.netcfg_crc,
        });
    }

    with_active_mount_dev(|state, dev| {
        flush_state_on(&mut state.indfs, dev, &mut state.meta, ui, force_all)
    })
}

fn with_active_mount_dev<T>(
    f: impl FnOnce(&mut PersistMountState, &mut dyn BlockDevice) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let state = PERSIST_MOUNT
        .lock()
        .take()
        .ok_or_else(|| PERSIST_HEALTH.lock().last_error.unwrap_or("ENODEV: Persistent storage unavailable"))?;

    let mut indfs = state.indfs;
    let mut meta = state.meta;
    let restored_existing = state.restored_existing;
    let mut sim_dev = state.sim_dev;

    let mut wrapper = PersistMountState {
        indfs,
        meta,
        restored_existing,
        sim_dev: None,
    };

    let (backend, res) = if let Some(ref mut sdev) = sim_dev {
        ("SimBlock", f(&mut wrapper, &mut **sdev))
    } else if uses_hanoip_ufs_persist() {
        #[cfg(not(test))]
        {
            let mut ufs_dev = crate::hal::platform::ufs_hanoip::UFS_HANOIP_PERSIST_DEVICE.lock();
            ("UFS-Hanoip", f(&mut wrapper, &mut *ufs_dev))
        }
        #[cfg(test)]
        {
            ("Test", Err("ENODEV: Test mode uses explicit BlockDevice"))
        }
    } else {
        let mut dev = crate::drivers::virtio_blk::VIRTIO_BLK_DEVICE.lock();
        ("VirtIO-Blk", f(&mut wrapper, &mut *dev))
    };

    indfs = wrapper.indfs;
    meta = wrapper.meta;
    update_health_from_mount(&indfs, backend, false);
    if let Err(err_s) = res {
        let mut h = PERSIST_HEALTH.lock();
        h.last_error = Some(err_s);
        h.failure_reason = if err_s.contains("EROFS") {
            PersistFailureReason::ReadOnlyMedium
        } else if err_s.contains("Inode table full") {
            PersistFailureReason::InodeTableFull
        } else if err_s.contains("ENOSPC") {
            PersistFailureReason::OutOfBlocks
        } else if err_s.contains("EIO") {
            PersistFailureReason::IoError
        } else {
            PersistFailureReason::None
        };
    }

    *PERSIST_MOUNT.lock() = Some(PersistMountState {
        indfs,
        meta,
        restored_existing,
        sim_dev,
    });
    res
}

/// Atomically persists an arbitrary named multi-block blob (e.g. screenshot QOI/BMP, media asset) to IndFS.
pub fn save_named_blob(name: &str, data: &[u8]) -> Result<u32, &'static str> {
    with_active_mount_dev(|state, dev| {
        let res = state.indfs.write_blob_extent(dev, name, data);
        let ino = match res {
            Ok(id) => id,
            Err(e) if e.contains("ENOSPC") => {
                if state.indfs.purge_stale_temp_files(dev) > 0 {
                    state.indfs.write_blob_extent(dev, name, data)?
                } else {
                    return Err(e);
                }
            }
            Err(e) => return Err(e),
        };
        state.indfs.sync_clean(dev)?;
        Ok(ino)
    })
}

/// Reads an existing multi-block blob into `out`, verifying every block's CRC32C checksum.
pub fn read_named_blob_into(name: &str, out: &mut [u8]) -> Result<usize, &'static str> {
    with_active_mount_dev(|state, dev| state.indfs.read_blob_into(dev, name, out))
}

/// Deletes a named blob cleanly and syncs IndFS metadata.
pub fn delete_named_blob(name: &str) -> Result<bool, &'static str> {
    with_active_mount_dev(|state, dev| {
        let deleted = state.indfs.delete_file(dev, name)?;
        if deleted {
            state.indfs.sync_clean(dev)?;
        }
        Ok(deleted)
    })
}

pub fn begin_streaming_blob(temp_name: &str, reserved_bytes: u64) -> Result<u32, &'static str> {
    with_active_mount_dev(|state, dev| state.indfs.begin_streaming_blob(dev, temp_name, reserved_bytes))
}

pub fn write_streaming_blob_chunk(
    temp_name: &str,
    offset: usize,
    data: &[u8],
) -> Result<usize, &'static str> {
    with_active_mount_dev(|state, dev| state.indfs.write_blob_chunk_at(dev, temp_name, offset, data))
}

pub fn finalize_streaming_blob(
    temp_name: &str,
    final_name: &str,
    exact_bytes: u64,
) -> Result<u32, &'static str> {
    with_active_mount_dev(|state, dev| state.indfs.finalize_streaming_blob(dev, temp_name, final_name, exact_bytes))
}

pub fn read_named_blob_chunk_at(
    name: &str,
    offset: usize,
    out: &mut [u8],
) -> Result<usize, &'static str> {
    with_active_mount_dev(|state, dev| state.indfs.read_blob_chunk_at(dev, name, offset, out))
}

pub fn list_active_files(out: &mut [([u8; 24], u8, u64)]) -> usize {
    PERSIST_MOUNT
        .lock()
        .as_ref()
        .map_or(0, |m| m.indfs.list_regular_files(out))
}

pub fn named_blob_size(name: &str) -> Option<usize> {
    PERSIST_MOUNT.lock().as_ref().and_then(|m| m.indfs.file_size(name))
}

pub fn free_data_blocks_estimate() -> u64 {
    PERSIST_MOUNT
        .lock()
        .as_ref()
        .map_or(0, |m| m.indfs.free_data_blocks_estimate())
}

pub fn is_persistent_active() -> bool {
    PERSIST_MOUNT.lock().is_some()
}

pub fn persisted_boot_count() -> u64 {
    PERSIST_MOUNT.lock().as_ref().map_or(0, |m| m.meta.boot_count)
}

pub fn persistent_restored_existing() -> bool {
    PERSIST_MOUNT
        .lock()
        .as_ref()
        .map_or(false, |m| m.restored_existing)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagnosticPersistHeader {
    pub boot_seq: u32,
    pub prev_panic: bool,
    pub partial_recovery: bool,
    pub dropped_records: u64,
    pub payload_len: usize,
}

/// Encodes a CRC32C-sealed diagnostic crash/boot log blob (`HEADER 36B + payload`) for `IndFs` WAL persistence.
pub fn encode_diagnostic_blob(
    boot_seq: u32,
    prev_panic: bool,
    partial_recovery: bool,
    dropped_records: u64,
    payload: &[u8],
    out: &mut [u8],
) -> Result<usize, &'static str> {
    if out.len() < DIAG_LOG_HDR_BYTES {
        return Err("EINVAL: Diagnostic output buffer too small");
    }
    let plen = payload.len().min(out.len() - DIAG_LOG_HDR_BYTES);
    out[..4].copy_from_slice(&DIAG_LOG_MAGIC);
    out[4..8].copy_from_slice(&DIAG_LOG_VERSION.to_le_bytes());
    out[8..12].copy_from_slice(&boot_seq.to_le_bytes());
    out[12] = prev_panic as u8;
    out[13] = partial_recovery as u8;
    out[14] = 0;
    out[15] = 0;
    out[16..24].copy_from_slice(&dropped_records.to_le_bytes());
    out[24..28].copy_from_slice(&(plen as u32).to_le_bytes());
    out[DIAG_LOG_HDR_BYTES..DIAG_LOG_HDR_BYTES + plen].copy_from_slice(&payload[..plen]);
    let crc = crate::fs::crc32::crc32c(&out[..28]) ^ crate::fs::crc32::crc32c(&payload[..plen]);
    out[28..32].copy_from_slice(&crc.to_le_bytes());
    out[32..36].copy_from_slice(&DIAG_LOG_MAGIC);
    Ok(DIAG_LOG_HDR_BYTES + plen)
}

/// Verifies and decodes a persisted diagnostic log blob, rejecting invalid, truncated, or corrupted records.
pub fn decode_diagnostic_blob<'a>(
    raw: &'a [u8],
) -> Result<(DiagnosticPersistHeader, &'a [u8]), &'static str> {
    if raw.len() < DIAG_LOG_HDR_BYTES {
        return Err("EIO: Truncated diagnostic header");
    }
    if raw[..4] != DIAG_LOG_MAGIC || raw[32..36] != DIAG_LOG_MAGIC {
        return Err("EIO: Invalid diagnostic magic");
    }
    let ver = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
    if ver != DIAG_LOG_VERSION {
        return Err("EINVAL: Unsupported diagnostic log version");
    }
    let boot_seq = u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]);
    let prev_panic = raw[12] != 0;
    let partial_recovery = raw[13] != 0;
    let dropped_records = u64::from_le_bytes([
        raw[16], raw[17], raw[18], raw[19], raw[20], raw[21], raw[22], raw[23],
    ]);
    let plen = u32::from_le_bytes([raw[24], raw[25], raw[26], raw[27]]) as usize;
    let total = DIAG_LOG_HDR_BYTES
        .checked_add(plen)
        .ok_or("EIO: Diagnostic length overflow")?;
    if total > raw.len() {
        return Err("EIO: Incomplete diagnostic payload");
    }
    let stored_crc = u32::from_le_bytes([raw[28], raw[29], raw[30], raw[31]]);
    let payload = &raw[DIAG_LOG_HDR_BYTES..total];
    let calc = crate::fs::crc32::crc32c(&raw[..28]) ^ crate::fs::crc32::crc32c(payload);
    if calc != stored_crc {
        return Err("EIO: Diagnostic payload CRC32C mismatch");
    }
    Ok((
        DiagnosticPersistHeader {
            boot_seq,
            prev_panic,
            partial_recovery,
            dropped_records,
            payload_len: plen,
        },
        payload,
    ))
}

/// Persists sealed diagnostic log bytes cleanly to WAL-journaled `IndFs` (`FILE_DIAG_LOG`).
pub fn save_diagnostic_snapshot_on<D: BlockDevice + ?Sized>(
    indfs: &mut IndFs,
    dev: &mut D,
    boot_seq: u32,
    prev_panic: bool,
    partial_recovery: bool,
    dropped_records: u64,
    payload: &[u8],
) -> Result<usize, &'static str> {
    let mut blob = [0u8; 4096];
    let total = encode_diagnostic_blob(
        boot_seq,
        prev_panic,
        partial_recovery,
        dropped_records,
        payload,
        &mut blob,
    )?;
    let _ = indfs.write_blob_extent(dev, FILE_DIAG_LOG, &blob[..total])?;
    indfs.sync_clean(dev)?;
    Ok(total)
}

/// Reads and verifies `FILE_DIAG_LOG` from a mounted `IndFs` volume into `out_payload`.
pub fn load_diagnostic_snapshot_on<D: BlockDevice + ?Sized>(
    indfs: &IndFs,
    dev: &D,
    out_payload: &mut [u8],
) -> Result<DiagnosticPersistHeader, &'static str> {
    let sz = indfs
        .file_size(FILE_DIAG_LOG)
        .ok_or("ENOENT: No persisted diagnostic snapshot")?;
    if sz > 4096 {
        return Err("EIO: Diagnostic blob exceeds 4KB limit");
    }
    let mut blob = [0u8; 4096];
    let got = indfs.read_blob_into(dev, FILE_DIAG_LOG, &mut blob[..sz])?;
    let (hdr, payload) = decode_diagnostic_blob(&blob[..got])?;
    let take = payload.len().min(out_payload.len());
    out_payload[..take].copy_from_slice(&payload[..take]);
    Ok(hdr)
}

/// Saves current `ramoops` / `logger` diagnostics onto the active `IndFs` mount if available.
pub fn save_active_diagnostic_snapshot() -> Result<usize, &'static str> {
    let rstat = crate::hal::platform::ramoops::status();
    let lstat = crate::logger::diag_stats();
    let mut text = [0u8; 4000];
    let (from_prev, klen) = crate::hal::platform::ramoops::copy_last_kmsg(&mut text);
    let len = if from_prev && klen > 0 {
        klen
    } else {
        crate::logger::copy_diag_ring(&mut text)
    };
    with_active_mount_dev(|state, dev| {
        save_diagnostic_snapshot_on(
            &mut state.indfs,
            dev,
            rstat.boot_seq,
            rstat.prev_panic,
            rstat.prev_partial_recovery,
            lstat.dropped_records,
            &text[..len],
        )
    })
}

/// Mounts an explicit simulated block device into `PERSIST_MOUNT` for deterministic host/QEMU verification
/// when no physical VirtIO-BLK or UFS partition is attached. Never overwrites an already-mounted live disk.
pub fn mount_sim_device_if_absent(block_count: usize) -> Result<bool, &'static str> {
    if is_persistent_active() {
        return Ok(false);
    }
    let mut dev = Box::new(crate::fs::block::SimBlockDevice::with_blocks(block_count));
    let indfs = Box::new(IndFs::format(&mut *dev)?);
    update_health_from_mount(&indfs, "SimBlock", false);
    *PERSIST_MOUNT.lock() = Some(PersistMountState {
        indfs,
        meta: PersistentBootMeta::empty(),
        restored_existing: false,
        sim_dev: Some(dev),
    });
    Ok(true)
}

pub fn unmount_active_for_test() {
    let _ = PERSIST_MOUNT.lock().take();
    *PERSIST_HEALTH.lock() = PersistStorageHealth::unmounted();
}

pub fn vfs_open_or_create(
    caller_pid: u32,
    name: &str,
    create: bool,
    want_write: bool,
    perms: u16,
) -> Result<IndFsFileStat, &'static str> {
    with_active_mount_dev(|state, dev| {
        if let Some(st) = state.indfs.stat_file(name) {
            let slot = (st.inode_num as usize).saturating_sub(1);
            if !state.indfs.inodes[slot].check_access(caller_pid, want_write) {
                return Err("EPERM: Permission denied by IndFS owner/mode");
            }
            return Ok(st);
        }
        if !create {
            return Err("ENOENT: File not found");
        }
        let eff_perms = if perms == 0 { DEFAULT_FILE_PERMS } else { perms };
        let _ino = state
            .indfs
            .create_file_with_perms(dev, name, caller_pid, eff_perms)?;
        state
            .indfs
            .stat_file(name)
            .ok_or("EIO: Created file missing from inode table")
    })
}

pub fn vfs_mkdir(caller_pid: u32, name: &str, perms: u16) -> Result<IndFsFileStat, &'static str> {
    with_active_mount_dev(|state, dev| {
        let eff = if perms == 0 { DEFAULT_DIR_PERMS } else { perms };
        let _ = state.indfs.mkdir(dev, name, caller_pid, eff)?;
        state
            .indfs
            .stat_file(name)
            .ok_or("EIO: Created directory missing")
    })
}

pub fn vfs_read_at(
    caller_pid: u32,
    name: &str,
    offset: usize,
    out: &mut [u8],
) -> Result<usize, &'static str> {
    with_active_mount_dev(|state, dev| {
        let st = state.indfs.stat_file(name).ok_or("ENOENT: File not found")?;
        if st.is_dir {
            return Err("EISDIR: Cannot read directory bytes");
        }
        let slot = (st.inode_num as usize).saturating_sub(1);
        if !state.indfs.inodes[slot].check_access(caller_pid, false) {
            return Err("EPERM: Read permission denied");
        }
        state.indfs.read_blob_chunk_at(dev, name, offset, out)
    })
}

pub fn vfs_write_all(
    caller_pid: u32,
    name: &str,
    data: &[u8],
    append: bool,
) -> Result<usize, &'static str> {
    with_active_mount_dev(|state, dev| {
        let st = state.indfs.stat_file(name).ok_or("ENOENT: File not found")?;
        if st.is_dir {
            return Err("EISDIR: Cannot write directory");
        }
        let slot = (st.inode_num as usize).saturating_sub(1);
        if !state.indfs.inodes[slot].check_access(caller_pid, true) {
            return Err("EPERM: Write permission denied");
        }
        if append {
            let n = state.indfs.append_file(dev, name, data)?;
            state.indfs.sync_clean(dev)?;
            Ok(n)
        } else {
            let perms = state.indfs.inodes[slot].perms();
            let owner = state.indfs.inodes[slot].owner_pid();
            let new_ino = state.indfs.write_blob_extent(dev, name, data)?;
            let nslot = (new_ino as usize).saturating_sub(1);
            if owner != 0 || perms != DEFAULT_FILE_PERMS {
                state.indfs.inodes[nslot].set_owner_pid(owner);
                state.indfs.inodes[nslot].set_perms(perms);
                state.indfs.inodes[nslot].crc32c = state.indfs.inodes[nslot].compute_checksum();
            }
            state.indfs.sync_clean(dev)?;
            Ok(data.len())
        }
    })
}

pub fn vfs_unlink(caller_pid: u32, name: &str) -> Result<bool, &'static str> {
    with_active_mount_dev(|state, dev| {
        let st = state.indfs.stat_file(name).ok_or("ENOENT: File not found")?;
        let slot = (st.inode_num as usize).saturating_sub(1);
        if !state.indfs.inodes[slot].check_access(caller_pid, true) {
            return Err("EPERM: Unlink permission denied");
        }
        let deleted = state.indfs.delete_file(dev, name)?;
        if deleted {
            state.indfs.sync_clean(dev)?;
        }
        Ok(deleted)
    })
}

pub fn vfs_rename(caller_pid: u32, old_name: &str, new_name: &str) -> Result<u32, &'static str> {
    with_active_mount_dev(|state, dev| {
        let st = state.indfs.stat_file(old_name).ok_or("ENOENT: Source not found")?;
        let slot = (st.inode_num as usize).saturating_sub(1);
        if !state.indfs.inodes[slot].check_access(caller_pid, true) {
            return Err("EPERM: Rename permission denied");
        }
        let ino = state.indfs.rename_file(dev, old_name, new_name)?;
        state.indfs.sync_clean(dev)?;
        Ok(ino)
    })
}

pub fn vfs_stat(caller_pid: u32, name: &str) -> Result<IndFsFileStat, &'static str> {
    with_active_mount_dev(|state, _dev| {
        let st = state.indfs.stat_file(name).ok_or("ENOENT: Entry not found")?;
        let slot = (st.inode_num as usize).saturating_sub(1);
        if !state.indfs.inodes[slot].check_access(caller_pid, false) {
            return Err("EPERM: Stat permission denied");
        }
        Ok(st)
    })
}

pub fn vfs_readdir(out: &mut [IndFsDirEntry]) -> Result<usize, &'static str> {
    with_active_mount_dev(|state, _dev| Ok(state.indfs.list_entries(true, out)))
}

pub fn vfs_sync() -> Result<(), &'static str> {
    with_active_mount_dev(|state, dev| state.indfs.sync_clean(dev))
}

// ============================================================================
// Per-Process VFS Open-File Descriptor Table (`SYS_FS_OPEN..SYS_FS_CLOSE`)
// ============================================================================

const MAX_VFS_FDS: usize = 64;
pub const VFS_O_RDONLY: u64 = 1;
pub const VFS_O_WRONLY: u64 = 2;
pub const VFS_O_RDWR: u64 = 3;
pub const VFS_O_CREAT: u64 = 4;
pub const VFS_O_APPEND: u64 = 8;
pub const VFS_O_TRUNC: u64 = 16;

#[derive(Clone, Copy)]
struct VfsFdSlot {
    active: bool,
    pid: u32,
    name: [u8; 24],
    name_len: u8,
    offset: usize,
    can_read: bool,
    can_write: bool,
    append: bool,
}

impl VfsFdSlot {
    const fn empty() -> Self {
        Self {
            active: false,
            pid: 0,
            name: [0u8; 24],
            name_len: 0,
            offset: 0,
            can_read: false,
            can_write: false,
            append: false,
        }
    }
}

static VFS_FD_TABLE: Spinlock<[VfsFdSlot; MAX_VFS_FDS]> =
    Spinlock::new([const { VfsFdSlot::empty() }; MAX_VFS_FDS]);

pub fn vfs_fd_open(pid: u32, name: &str, flags: u64, perms: u16) -> Result<(usize, u32), &'static str> {
    if name.is_empty() || name.len() > 24 || name.contains("..") || name.contains('/') {
        return Err("EINVAL: Invalid IndFS filename");
    }
    let rw_bits = flags & 3;
    let can_write = rw_bits == VFS_O_WRONLY || rw_bits == VFS_O_RDWR;
    let can_read = rw_bits == VFS_O_RDONLY || rw_bits == VFS_O_RDWR || rw_bits == 0;
    let create = (flags & VFS_O_CREAT) != 0;
    let append = (flags & VFS_O_APPEND) != 0;
    let trunc = (flags & VFS_O_TRUNC) != 0;

    let st = vfs_open_or_create(pid, name, create, can_write || trunc, perms)?;
    if st.is_dir {
        return Err("EISDIR: Target is a directory");
    }
    if trunc && can_write {
        let _ = vfs_write_all(pid, name, &[], false)?;
    }
    let init_offset = if append { st.size_bytes as usize } else { 0 };

    let mut tbl = VFS_FD_TABLE.lock();
    let slot_idx = tbl
        .iter()
        .position(|s| !s.active)
        .ok_or("ENOSPC: Process FD table exhausted")?;
    let mut nm = [0u8; 24];
    let nlen = name.len().min(24);
    nm[..nlen].copy_from_slice(&name.as_bytes()[..nlen]);
    tbl[slot_idx] = VfsFdSlot {
        active: true,
        pid,
        name: nm,
        name_len: nlen as u8,
        offset: init_offset,
        can_read,
        can_write,
        append,
    };
    Ok((slot_idx, st.inode_num))
}

pub fn vfs_fd_read(pid: u32, slot_idx: usize, out: &mut [u8]) -> Result<usize, &'static str> {
    let (name_buf, name_len, off) = {
        let tbl = VFS_FD_TABLE.lock();
        if slot_idx >= MAX_VFS_FDS || !tbl[slot_idx].active || tbl[slot_idx].pid != pid {
            return Err("EBADF: Invalid file descriptor");
        }
        if !tbl[slot_idx].can_read {
            return Err("EPERM: FD not opened for reading");
        }
        (tbl[slot_idx].name, tbl[slot_idx].name_len as usize, tbl[slot_idx].offset)
    };
    let name_s = core::str::from_utf8(&name_buf[..name_len]).map_err(|_| "EINVAL: Bad filename")?;
    let got = vfs_read_at(pid, name_s, off, out)?;
    let mut tbl = VFS_FD_TABLE.lock();
    if slot_idx < MAX_VFS_FDS && tbl[slot_idx].active && tbl[slot_idx].pid == pid {
        tbl[slot_idx].offset = tbl[slot_idx].offset.saturating_add(got);
    }
    Ok(got)
}

pub fn vfs_fd_write(pid: u32, slot_idx: usize, data: &[u8]) -> Result<usize, &'static str> {
    let (name_buf, name_len, append) = {
        let tbl = VFS_FD_TABLE.lock();
        if slot_idx >= MAX_VFS_FDS || !tbl[slot_idx].active || tbl[slot_idx].pid != pid {
            return Err("EBADF: Invalid file descriptor");
        }
        if !tbl[slot_idx].can_write {
            return Err("EPERM: FD not opened for writing");
        }
        (tbl[slot_idx].name, tbl[slot_idx].name_len as usize, tbl[slot_idx].append)
    };
    let name_s = core::str::from_utf8(&name_buf[..name_len]).map_err(|_| "EINVAL: Bad filename")?;
    let wrote = vfs_write_all(pid, name_s, data, append)?;
    let mut tbl = VFS_FD_TABLE.lock();
    if slot_idx < MAX_VFS_FDS && tbl[slot_idx].active && tbl[slot_idx].pid == pid {
        tbl[slot_idx].offset = tbl[slot_idx].offset.saturating_add(wrote);
    }
    Ok(wrote)
}

pub fn vfs_fd_close(pid: u32, slot_idx: usize) -> Result<(), &'static str> {
    let mut tbl = VFS_FD_TABLE.lock();
    if slot_idx >= MAX_VFS_FDS || !tbl[slot_idx].active || tbl[slot_idx].pid != pid {
        return Err("EBADF: Invalid file descriptor");
    }
    tbl[slot_idx] = VfsFdSlot::empty();
    Ok(())
}

pub fn vfs_close_all_for_pid(pid: u32) {
    let mut tbl = VFS_FD_TABLE.lock();
    for s in tbl.iter_mut() {
        if s.active && s.pid == pid {
            *s = VfsFdSlot::empty();
        }
    }
}

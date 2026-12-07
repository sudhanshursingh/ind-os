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
use crate::fs::indfs::{IndFs, Superblock, SUPERBLOCK_BLOCK_NUM};
use crate::sync::Spinlock;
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

struct PersistMountState {
    indfs: Box<IndFs>,
    meta: PersistentBootMeta,
    restored_existing: bool,
}

static PERSIST_MOUNT: Spinlock<Option<PersistMountState>> = Spinlock::new(None);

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

    let res = if uses_hanoip_ufs_persist() {
        #[cfg(not(test))]
        {
            let mut ufs_dev = crate::hal::platform::ufs_hanoip::UFS_HANOIP_PERSIST_DEVICE.lock();
            if ufs_dev.init_persistent_hanoip().is_err() {
                ui.settings.set_persistence_posture(PersistencePosture::RamOnlyGuarded);
                ui.persisted_boot_count = 0;
                return PersistentBootReport::unavailable();
            }
            boot_init_and_load_on(&mut *ufs_dev, ui, now_utc_sec, now_mono_ms)
        }
        #[cfg(test)]
        {
            Err("ENODEV: Test mode uses explicit BlockDevice")
        }
    } else {
        if crate::drivers::virtio_blk::init_virtio_blk().is_err() {
            ui.settings.set_persistence_posture(PersistencePosture::RamOnlyGuarded);
            ui.persisted_boot_count = 0;
            return PersistentBootReport::unavailable();
        }
        let mut dev = crate::drivers::virtio_blk::VIRTIO_BLK_DEVICE.lock();
        boot_init_and_load_on(&mut *dev, ui, now_utc_sec, now_mono_ms)
    };

    match res {
        Ok((indfs, meta, rep)) => {
            *PERSIST_MOUNT.lock() = Some(PersistMountState {
                indfs,
                meta,
                restored_existing: rep.mounted_existing,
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
        Err(_) => {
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
    let mut state = PERSIST_MOUNT
        .lock()
        .take()
        .ok_or("ENODEV: Persistent storage unavailable")?;

    let res = if uses_hanoip_ufs_persist() {
        #[cfg(not(test))]
        {
            let mut ufs_dev = crate::hal::platform::ufs_hanoip::UFS_HANOIP_PERSIST_DEVICE.lock();
            f(&mut state, &mut *ufs_dev)
        }
        #[cfg(test)]
        {
            Err("ENODEV: Test mode uses explicit BlockDevice")
        }
    } else {
        let mut dev = crate::drivers::virtio_blk::VIRTIO_BLK_DEVICE.lock();
        f(&mut state, &mut *dev)
    };

    *PERSIST_MOUNT.lock() = Some(state);
    res
}

/// Atomically persists an arbitrary named multi-block blob (e.g. screenshot QOI/BMP, media asset) to IndFS.
pub fn save_named_blob(name: &str, data: &[u8]) -> Result<u32, &'static str> {
    with_active_mount_dev(|state, dev| {
        let ino = state.indfs.write_blob_extent(dev, name, data)?;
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

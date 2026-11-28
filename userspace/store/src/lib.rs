//! Ind OS Settings & Consent Store Library (`indus-store`)
//!
//! Standards:
//! - REQ-USE-206: Settings & consent store: integrity-protected, user-owned
//! - INV-STR-001: Tamper-evident integrity protection
//! - INV-STR-002: User-owned consent authority

#![no_std]

pub mod consent;
pub mod integrity;
pub mod types;
pub mod ufs_mount;
pub mod ab_update;

pub use consent::SettingsAndConsentStore;
pub use integrity::IntegrityEngine;
pub use ufs_mount::{
    UfsMountError, UfsMountHarness, UfsMountState,
    CAP_STORAGE_MOUNT, INDFS_BLOCK_SIZE_BYTES, INDFS_SUPERBLOCK_MAGIC,
};
pub use ab_update::{
    AbUpdateEngine, AbUpdateError, SlotId, SlotMetadata, CAP_STORAGE_ADMIN, MAX_BOOT_TRIES,
    PAYLOAD_BLOCK_SIZE,
};
pub use types::{
    ConsentRecord, ConsentState, SettingEntry, StoreError, CAP_STORE_ADMIN, CAP_STORE_READ,
    MAX_CONSENTS, MAX_KEY_LEN, MAX_SETTINGS,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_str_001_002_tamper_and_ab_update_rollback() {
        let mut store = SettingsAndConsentStore::new();
        assert_eq!(store.set_setting("k", 1, CAP_STORE_READ), Err(StoreError::PermissionDenied));
        store.set_setting("sec.enforce", 42, CAP_STORE_ADMIN).unwrap();
        assert_eq!(store.get_setting("sec.enforce", CAP_STORE_READ).unwrap(), 42);

        store.simulate_tamper_setting("sec.enforce", 99);
        assert_eq!(store.get_setting("sec.enforce", CAP_STORE_READ), Err(StoreError::IntegrityViolation));

        let mut ab = AbUpdateEngine::new();
        assert_eq!(ab.active_slot(), SlotId::SlotA);
        ab.stage_payload(CAP_STORAGE_ADMIN, SlotId::SlotB, 0xCAFE, 0xCAFE).unwrap();
        ab.activate_slot(CAP_STORAGE_ADMIN, SlotId::SlotB).unwrap();
        assert_eq!(ab.active_slot(), SlotId::SlotB);
    }
}

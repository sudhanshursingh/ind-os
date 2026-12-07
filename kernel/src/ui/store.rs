//! Native Ind Store UI & Package Repository State (`C4`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap allocation (`INV-COMP-002`).
//! Manages local signed native package repository (`.ipk`), kernel-enforced install
//! permission approval prompts, runtime permission revocation, install/uninstall/launch,
//! and IndFS persistence (`store.db`).

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};

pub const STORE_BLOCK_BYTES: usize = 4096;
pub const STORE_MAGIC: [u8; 4] = *b"ISTR";
pub const STORE_FORMAT_VER: u32 = 1;
pub const MAX_STORE_PACKAGES: usize = 4;

pub const IPK_PERM_STORAGE: u16 = 1 << 0;
pub const IPK_PERM_AUDIO: u16 = 1 << 1;
pub const IPK_PERM_LOCATION: u16 = 1 << 2;
pub const IPK_PERM_NETWORK: u16 = 1 << 3;
pub const IPK_PERM_CAMERA: u16 = 1 << 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreTab {
    Catalog = 0,
    Installed = 1,
    PermPrompt = 2,
    AppRunner = 3,
    Detail = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreCategory {
    All = 0,
    Utilities = 1,
    Navigation = 2,
    Audio = 3,
    Productivity = 4,
}

impl StoreCategory {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Utilities,
        Self::Navigation,
        Self::Audio,
        Self::Productivity,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Utilities => "Utilities",
            Self::Navigation => "Maps",
            Self::Audio => "Audio",
            Self::Productivity => "Tools",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallVerifyError {
    InvalidMagic,
    CorruptSha256,
    InvalidSignature,
    ProtectedPathViolation,
    PermissionDeniedByUser,
    StorageUnavailable,
    PackageNotFound,
}

impl InstallVerifyError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::InvalidMagic => "Rejected: Invalid IPK package header",
            Self::CorruptSha256 => "Rejected: SHA-256 integrity mismatch",
            Self::InvalidSignature => "Rejected: Untrusted/forged signature",
            Self::ProtectedPathViolation => "Rejected: Attempted protected OS path overwrite",
            Self::PermissionDeniedByUser => "Install canceled: permissions not approved",
            Self::StorageUnavailable => "IndFS storage unavailable for package write",
            Self::PackageNotFound => "Package not found in repository",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorePackageEntry {
    pub pkg_id: &'static str,
    pub title: &'static str,
    pub version: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub indfs_blob_name: &'static str,
    pub declared_perms: u16,
    pub granted_perms: u16,
    pub installed: bool,
    pub signature_verified: bool,
    pub sha256_prefix: [u8; 4],
    pub size_bytes: u32,
}

pub struct IndStoreState {
    pub tab: StoreTab,
    pub packages: [StorePackageEntry; MAX_STORE_PACKAGES],
    pub selected_idx: usize,
    pub pending_perm_mask: u16,
    pub running_idx: Option<usize>,
    pub runner_ticks: u32,
    pub last_status: &'static str,
    pub last_error: Option<&'static str>,
    pub saved_crc32c: u32,
}

impl IndStoreState {
    pub const fn new() -> Self {
        Self {
            tab: StoreTab::Catalog,
            packages: [
                StorePackageEntry {
                    pkg_id: "org.indos.unitconv",
                    title: "Unit Converter",
                    version: "1.2.0",
                    category: "Productivity",
                    description: "Offline length, mass & thermal converter",
                    indfs_blob_name: "pkg_unitconv.ipk",
                    declared_perms: IPK_PERM_STORAGE,
                    granted_perms: 0,
                    installed: false,
                    signature_verified: false,
                    sha256_prefix: [0; 4],
                    size_bytes: 0,
                },
                StorePackageEntry {
                    pkg_id: "org.indos.compass",
                    title: "Field Compass",
                    version: "1.0.4",
                    category: "Navigation",
                    description: "Compass & location coordinate viewer",
                    indfs_blob_name: "pkg_compass.ipk",
                    declared_perms: IPK_PERM_LOCATION | IPK_PERM_STORAGE,
                    granted_perms: 0,
                    installed: false,
                    signature_verified: false,
                    sha256_prefix: [0; 4],
                    size_bytes: 0,
                },
                StorePackageEntry {
                    pkg_id: "org.indos.tonegen",
                    title: "Synth Pad",
                    version: "1.1.0",
                    category: "Audio",
                    description: "48 kHz test tone & stereo wave pad",
                    indfs_blob_name: "pkg_tonegen.ipk",
                    declared_perms: IPK_PERM_AUDIO | IPK_PERM_STORAGE,
                    granted_perms: 0,
                    installed: false,
                    signature_verified: false,
                    sha256_prefix: [0; 4],
                    size_bytes: 0,
                },
                StorePackageEntry {
                    pkg_id: "org.indos.netdiag",
                    title: "Net Probe",
                    version: "1.0.1",
                    category: "Utilities",
                    description: "Wi-Fi IPv4/DHCP & DNS transport checker",
                    indfs_blob_name: "pkg_netdiag.ipk",
                    declared_perms: IPK_PERM_NETWORK | IPK_PERM_STORAGE,
                    granted_perms: 0,
                    installed: false,
                    signature_verified: false,
                    sha256_prefix: [0; 4],
                    size_bytes: 0,
                },
            ],
            selected_idx: 0,
            pending_perm_mask: 0,
            running_idx: None,
            runner_ticks: 0,
            last_status: "Ind Store Package Catalog",
            last_error: None,
            saved_crc32c: 0,
        }
    }

    pub fn installed_count(&self) -> usize {
        self.packages.iter().filter(|p| p.installed).count()
    }

    pub fn open_install_prompt(&mut self, idx: usize) {
        if let Some(pkg) = self.packages.get(idx) {
            self.selected_idx = idx;
            self.pending_perm_mask = pkg.declared_perms;
            self.tab = StoreTab::PermPrompt;
            self.last_error = None;
        }
    }

    pub fn toggle_pending_perm(&mut self, bit: u16) {
        if (self.packages[self.selected_idx].declared_perms & bit) != 0 {
            self.pending_perm_mask ^= bit;
        }
    }

    pub fn toggle_installed_perm(&mut self, idx: usize, bit: u16) {
        if let Some(pkg) = self.packages.get_mut(idx) {
            if pkg.installed && (pkg.declared_perms & bit) != 0 {
                pkg.granted_perms ^= bit;
            }
        }
    }

    pub fn serialize_block(&mut self, out: &mut [u8; STORE_BLOCK_BYTES]) -> u32 {
        out.fill(0);
        let p = UI_BLOCK_HDR_LEN;
        for (i, pkg) in self.packages.iter().enumerate() {
            let base = p + i * 20;
            out[base] = pkg.installed as u8;
            out[base + 1] = pkg.signature_verified as u8;
            out[base + 2..base + 4].copy_from_slice(&pkg.granted_perms.to_le_bytes());
            out[base + 4..base + 8].copy_from_slice(&pkg.sha256_prefix);
            out[base + 8..base + 12].copy_from_slice(&pkg.size_bytes.to_le_bytes());
        }
        let _ = seal_ui_block(STORE_MAGIC, STORE_FORMAT_VER, MAX_STORE_PACKAGES * 20, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        self.saved_crc32c
    }

    pub fn deserialize_block(&mut self, blk: &[u8; STORE_BLOCK_BYTES]) -> Result<usize, &'static str> {
        let p = verify_ui_block(STORE_MAGIC, STORE_FORMAT_VER, blk)
            .ok_or("store_crc_or_magic_mismatch")?;
        if p.len() < MAX_STORE_PACKAGES * 20 {
            return Err("store_truncated");
        }
        for (i, pkg) in self.packages.iter_mut().enumerate() {
            let base = i * 20;
            pkg.installed = p[base] != 0;
            pkg.signature_verified = p[base + 1] != 0;
            pkg.granted_perms = u16::from_le_bytes([p[base + 2], p[base + 3]]) & pkg.declared_perms;
            pkg.sha256_prefix.copy_from_slice(&p[base + 4..base + 8]);
            pkg.size_bytes = u32::from_le_bytes([p[base + 8], p[base + 9], p[base + 10], p[base + 11]]);
        }
        Ok(self.installed_count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_state_install_permissions_and_persistence_roundtrip() {
        let mut st = IndStoreState::new();
        st.open_install_prompt(1);
        assert_eq!(st.tab, StoreTab::PermPrompt);
        st.toggle_pending_perm(IPK_PERM_LOCATION);
        assert_eq!(st.pending_perm_mask & IPK_PERM_LOCATION, 0);

        st.packages[1].installed = true;
        st.packages[1].signature_verified = true;
        st.packages[1].granted_perms = IPK_PERM_STORAGE;
        st.packages[1].size_bytes = 512;

        let mut blk = [0u8; STORE_BLOCK_BYTES];
        st.serialize_block(&mut blk);

        let mut restored = IndStoreState::new();
        assert_eq!(restored.deserialize_block(&blk).unwrap(), 1);
        assert!(restored.packages[1].installed);
        assert_eq!(restored.packages[1].granted_perms, IPK_PERM_STORAGE);
    }
}

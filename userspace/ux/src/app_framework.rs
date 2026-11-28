//! App Framework, Plain-Language Manifests & Sandboxing (SP-63, REQ-USE-207)
//!
//! Architectural Invariants:
//! - INV-APP-001: Plain-language manifest validation & capability bounds
//! - INV-APP-002: Sandboxed spawn binds exact declared capability mask
//! - INV-APP-003: User-mediated inter-app capability sharing

pub const MAX_SANDBOXED_APPS: usize = 8;
pub const MAX_ACTIVE_GRANTS: usize = 16;
pub const DEFAULT_APP_MEMORY_BUDGET_KB: usize = 16384; // 16MB default budget

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppFrameworkError {
    InvalidManifest,
    UndeclaredCapability,
    SandboxTableFull,
    GrantTableFull,
    AppNotFound,
    MediationRequired,
    UnconfirmedGrant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppManifest {
    pub app_id: &'static str,
    pub display_name: &'static str,
    pub declared_caps: u64,
    pub justification: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SandboxedApp {
    pub pid: u32,
    pub app_id: &'static str,
    pub declared_caps: u64,
    pub active_caps: u64,
    pub memory_budget_kb: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserMediationGrant {
    pub grant_id: u32,
    pub source_pid: u32,
    pub target_pid: u32,
    pub granted_cap: u64,
    pub consent_card_id: u32,
    pub is_active: bool,
    pub user_confirmed: bool,
}

pub struct AppFrameworkEngine {
    sandboxes: [Option<SandboxedApp>; MAX_SANDBOXED_APPS],
    active_grants: [Option<UserMediationGrant>; MAX_ACTIVE_GRANTS],
    app_count: usize,
    grant_count: usize,
    next_pid: u32,
    next_grant_id: u32,
}

impl AppFrameworkEngine {
    pub const fn new() -> Self {
        Self {
            sandboxes: [None; MAX_SANDBOXED_APPS],
            active_grants: [None; MAX_ACTIVE_GRANTS],
            app_count: 0,
            grant_count: 0,
            next_pid: 100,
            next_grant_id: 1,
        }
    }

    pub fn validate_manifest(&self, manifest: &AppManifest) -> Result<(), AppFrameworkError> {
        if manifest.app_id.is_empty() || manifest.display_name.is_empty() {
            return Err(AppFrameworkError::InvalidManifest);
        }
        // Manifest must have a human-readable justification for non-zero capabilities (REQ-USE-207)
        if manifest.declared_caps != 0 && manifest.justification.is_empty() {
            return Err(AppFrameworkError::InvalidManifest);
        }
        Ok(())
    }

    pub fn spawn_app(
        &mut self,
        manifest: &AppManifest,
        requested_caps: u64,
    ) -> Result<u32, AppFrameworkError> {
        self.validate_manifest(manifest)?;

        // Ensure app does not request capabilities outside declared manifest
        if (requested_caps & !manifest.declared_caps) != 0 {
            return Err(AppFrameworkError::UndeclaredCapability);
        }

        for slot in self.sandboxes.iter_mut() {
            if slot.is_none() {
                let pid = self.next_pid;
                self.next_pid += 1;
                *slot = Some(SandboxedApp {
                    pid,
                    app_id: manifest.app_id,
                    declared_caps: manifest.declared_caps,
                    active_caps: requested_caps,
                    memory_budget_kb: DEFAULT_APP_MEMORY_BUDGET_KB,
                });
                self.app_count += 1;
                return Ok(pid);
            }
        }
        Err(AppFrameworkError::SandboxTableFull)
    }

    pub fn create_user_grant(
        &mut self,
        source_pid: u32,
        target_pid: u32,
        cap_to_share: u64,
    ) -> Result<UserMediationGrant, AppFrameworkError> {
        // Source app must exist and own the capability
        let source_app = self.find_app(source_pid).ok_or(AppFrameworkError::AppNotFound)?;
        if (source_app.active_caps & cap_to_share) != cap_to_share {
            return Err(AppFrameworkError::UndeclaredCapability);
        }
        // Target app must exist
        self.find_app(target_pid).ok_or(AppFrameworkError::AppNotFound)?;

        let grant_id = self.next_grant_id;
        self.next_grant_id += 1;

        Ok(UserMediationGrant {
            grant_id,
            source_pid,
            target_pid,
            granted_cap: cap_to_share,
            consent_card_id: 0,
            is_active: false,
            user_confirmed: false, // Must be explicitly confirmed by user
        })
    }

    pub fn apply_user_grant(
        &mut self,
        grant: &mut UserMediationGrant,
        user_confirmed: bool,
    ) -> Result<(), AppFrameworkError> {
        if !user_confirmed {
            grant.user_confirmed = false;
            return Err(AppFrameworkError::UnconfirmedGrant);
        }

        grant.user_confirmed = true;
        grant.is_active = true;

        // Record grant in active_grants table
        let mut slot_found = false;
        for g_slot in self.active_grants.iter_mut() {
            if g_slot.is_none() {
                *g_slot = Some(*grant);
                self.grant_count += 1;
                slot_found = true;
                break;
            }
        }
        if !slot_found {
            return Err(AppFrameworkError::GrantTableFull);
        }

        // Transfer capability to target app
        for slot in self.sandboxes.iter_mut() {
            if let Some(ref mut app) = slot {
                if app.pid == grant.target_pid {
                    app.active_caps |= grant.granted_cap;
                    return Ok(());
                }
            }
        }

        Err(AppFrameworkError::AppNotFound)
    }

    /// Revokes all active grants where `pid` is the grantor, stripping caps from grantee.
    pub fn revoke_grants_for_process(&mut self, pid: u32) {
        for g_slot in self.active_grants.iter_mut() {
            if let Some(grant) = *g_slot {
                if grant.source_pid == pid {
                    let target_pid = grant.target_pid;
                    let cap = grant.granted_cap;
                    for slot in self.sandboxes.iter_mut() {
                        if let Some(ref mut app) = slot {
                            if app.pid == target_pid {
                                app.active_caps &= !cap;
                                break;
                            }
                        }
                    }
                    *g_slot = None;
                    self.grant_count = self.grant_count.saturating_sub(1);
                } else if grant.target_pid == pid {
                    *g_slot = None;
                    self.grant_count = self.grant_count.saturating_sub(1);
                }
            }
        }
    }

    pub fn cleanup_process(&mut self, pid: u32) {
        self.revoke_grants_for_process(pid);

        for slot in self.sandboxes.iter_mut() {
            if let Some(ref app) = slot {
                if app.pid == pid {
                    *slot = None;
                    self.app_count = self.app_count.saturating_sub(1);
                    break;
                }
            }
        }
    }

    pub fn find_app(&self, pid: u32) -> Option<&SandboxedApp> {
        for slot in self.sandboxes.iter() {
            if let Some(ref app) = slot {
                if app.pid == pid {
                    return Some(app);
                }
            }
        }
        None
    }

    pub fn app_count(&self) -> usize {
        self.app_count
    }

    pub fn grant_count(&self) -> usize {
        self.grant_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_app_001_002_003_sandbox_manifests_and_revocation() {
        let mut fw = AppFrameworkEngine::new();
        let bad_manifest = AppManifest {
            app_id: "org.indos.bad",
            display_name: "Bad",
            declared_caps: 0x01,
            justification: "",
        };
        assert_eq!(fw.validate_manifest(&bad_manifest), Err(AppFrameworkError::InvalidManifest));

        let m_src = AppManifest {
            app_id: "org.indos.files",
            display_name: "Files",
            declared_caps: 0x03,
            justification: "Read and write files",
        };
        let m_dst = AppManifest {
            app_id: "org.indos.notes",
            display_name: "Notes",
            declared_caps: 0x02,
            justification: "Write notes",
        };

        // Undeclared capability escalation denied
        assert_eq!(fw.spawn_app(&m_dst, 0x01), Err(AppFrameworkError::UndeclaredCapability));

        let p_src = fw.spawn_app(&m_src, 0x03).unwrap();
        let p_dst = fw.spawn_app(&m_dst, 0x02).unwrap();

        let mut grant = fw.create_user_grant(p_src, p_dst, 0x01).unwrap();
        assert_eq!(fw.apply_user_grant(&mut grant, false), Err(AppFrameworkError::UnconfirmedGrant));
        fw.apply_user_grant(&mut grant, true).unwrap();
        assert_eq!(fw.grant_count(), 1);
        assert_eq!(fw.find_app(p_dst).unwrap().active_caps & 0x01, 0x01);

        // Exiting/cleaning up grantor revokes transferred capabilities cleanly
        fw.cleanup_process(p_src);
        assert_eq!(fw.grant_count(), 0);
        assert_eq!(fw.find_app(p_dst).unwrap().active_caps & 0x01, 0);
    }
}

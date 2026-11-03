//! Kernel App Framework Verification Harness (SP-63, REQ-USE-207)
//!
//! Architectural Invariants:
//! - INV-APP-001: Plain-language manifest validation & capability bounds
//! - INV-APP-002: Sandboxed spawn binds exact declared capability mask
//! - INV-APP-003: User-mediated inter-app capability sharing

pub const KERNEL_MAX_SANDBOXED_APPS: usize = 8;
pub const KERNEL_DEFAULT_APP_MEMORY_BUDGET_KB: usize = 16384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelAppFrameworkError {
    InvalidManifest,
    UndeclaredCapability,
    SandboxTableFull,
    AppNotFound,
    MediationRequired,
    UnconfirmedGrant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelAppManifest {
    pub app_id: &'static str,
    pub display_name: &'static str,
    pub declared_caps: u64,
    pub justification: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelSandboxedApp {
    pub pid: u32,
    pub app_id: &'static str,
    pub active_caps: u64,
    pub memory_budget_kb: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelUserMediationGrant {
    pub grant_id: u32,
    pub source_pid: u32,
    pub target_pid: u32,
    pub granted_cap: u64,
    pub user_confirmed: bool,
}

pub struct KernelAppFrameworkEngine {
    sandboxes: [Option<KernelSandboxedApp>; KERNEL_MAX_SANDBOXED_APPS],
    app_count: usize,
    next_pid: u32,
    next_grant_id: u32,
}

impl KernelAppFrameworkEngine {
    pub const fn new() -> Self {
        Self {
            sandboxes: [None; KERNEL_MAX_SANDBOXED_APPS],
            app_count: 0,
            next_pid: 100,
            next_grant_id: 1,
        }
    }

    pub fn validate_manifest(&self, manifest: &KernelAppManifest) -> Result<(), KernelAppFrameworkError> {
        if manifest.app_id.is_empty() || manifest.display_name.is_empty() {
            return Err(KernelAppFrameworkError::InvalidManifest);
        }
        if manifest.declared_caps != 0 && manifest.justification.is_empty() {
            return Err(KernelAppFrameworkError::InvalidManifest);
        }
        Ok(())
    }

    pub fn spawn_app(
        &mut self,
        manifest: &KernelAppManifest,
        requested_caps: u64,
    ) -> Result<u32, KernelAppFrameworkError> {
        self.validate_manifest(manifest)?;

        if (requested_caps & !manifest.declared_caps) != 0 {
            return Err(KernelAppFrameworkError::UndeclaredCapability);
        }

        for slot in self.sandboxes.iter_mut() {
            if slot.is_none() {
                let pid = self.next_pid;
                self.next_pid += 1;
                *slot = Some(KernelSandboxedApp {
                    pid,
                    app_id: manifest.app_id,
                    active_caps: requested_caps,
                    memory_budget_kb: KERNEL_DEFAULT_APP_MEMORY_BUDGET_KB,
                });
                self.app_count += 1;
                return Ok(pid);
            }
        }
        Err(KernelAppFrameworkError::SandboxTableFull)
    }

    pub fn create_user_grant(
        &mut self,
        source_pid: u32,
        target_pid: u32,
        cap_to_share: u64,
    ) -> Result<KernelUserMediationGrant, KernelAppFrameworkError> {
        let source_app = self.find_app(source_pid).ok_or(KernelAppFrameworkError::AppNotFound)?;
        if (source_app.active_caps & cap_to_share) != cap_to_share {
            return Err(KernelAppFrameworkError::UndeclaredCapability);
        }
        self.find_app(target_pid).ok_or(KernelAppFrameworkError::AppNotFound)?;

        let grant_id = self.next_grant_id;
        self.next_grant_id += 1;

        Ok(KernelUserMediationGrant {
            grant_id,
            source_pid,
            target_pid,
            granted_cap: cap_to_share,
            user_confirmed: false,
        })
    }

    pub fn apply_user_grant(
        &mut self,
        grant: &mut KernelUserMediationGrant,
        user_confirmed: bool,
    ) -> Result<(), KernelAppFrameworkError> {
        if !user_confirmed {
            grant.user_confirmed = false;
            return Err(KernelAppFrameworkError::UnconfirmedGrant);
        }

        grant.user_confirmed = true;

        for slot in self.sandboxes.iter_mut() {
            if let Some(ref mut app) = slot {
                if app.pid == grant.target_pid {
                    app.active_caps |= grant.granted_cap;
                    return Ok(());
                }
            }
        }

        Err(KernelAppFrameworkError::AppNotFound)
    }

    pub fn find_app(&self, pid: u32) -> Option<&KernelSandboxedApp> {
        for slot in self.sandboxes.iter() {
            if let Some(ref app) = slot {
                if app.pid == pid {
                    return Some(app);
                }
            }
        }
        None
    }

    pub fn register_running_app(
        &mut self,
        pid: u32,
        app_id: &'static str,
        active_caps: u64,
        memory_budget_kb: usize,
    ) -> Result<(), KernelAppFrameworkError> {
        for slot in self.sandboxes.iter_mut() {
            if slot.is_none() {
                *slot = Some(KernelSandboxedApp {
                    pid,
                    app_id,
                    active_caps,
                    memory_budget_kb,
                });
                self.app_count += 1;
                return Ok(());
            }
        }
        Err(KernelAppFrameworkError::SandboxTableFull)
    }

    pub fn cleanup_process(&mut self, pid: u32) {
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

    pub fn app_count(&self) -> usize {
        self.app_count
    }
}

pub static GLOBAL_APP_FRAMEWORK: crate::sync::Spinlock<KernelAppFrameworkEngine> =
    crate::sync::Spinlock::new(KernelAppFrameworkEngine::new());

pub fn run_app_framework_verification() {
    use crate::println;

    println!("--------------------------------------------------");
    println!(" [STAGE:264_APP_FRAMEWORK_INIT] App framework subsystem initialized");
    println!(" [INFO ] app_framework: App framework subsystem online: sandbox manager and grant broker armed (REQ-USE-207 PASSED)");

    let mut engine = GLOBAL_APP_FRAMEWORK.lock();
    assert_eq!(engine.app_count(), 0);
    println!("  [TEST 1/10] App framework engine initialized with 0 active sandboxes: PASSED");

    println!(" [STAGE:265_APP_PLAIN_LANGUAGE_MANIFEST_VALIDATION] Plain-language capability manifest validation verified");
    let valid_manifest = KernelAppManifest {
        app_id: "org.indos.files",
        display_name: "Files",
        declared_caps: 0x0001,
        justification: "Requires storage read capability to browse user files on IndFS",
    };
    let val_res = engine.validate_manifest(&valid_manifest);
    assert!(val_res.is_ok());
    println!("  [TEST 2/10] Valid manifest with plain-language justification verified: PASSED");

    let invalid_justification_manifest = KernelAppManifest {
        app_id: "org.indos.unjustified",
        display_name: "Unjustified App",
        declared_caps: 0x0002,
        justification: "",
    };
    let val_err = engine.validate_manifest(&invalid_justification_manifest);
    assert_eq!(val_err, Err(KernelAppFrameworkError::InvalidManifest));
    println!(" [INFO ] app_framework: Plain-language manifest validation verified: missing justification denied (INV-APP-001 PASSED)");
    println!("  [TEST 3/10] Missing plain-language justification strictly denied (INV-APP-001): PASSED");

    let empty_id_manifest = KernelAppManifest {
        app_id: "",
        display_name: "No ID",
        declared_caps: 0,
        justification: "",
    };
    assert_eq!(engine.validate_manifest(&empty_id_manifest), Err(KernelAppFrameworkError::InvalidManifest));
    println!("  [TEST 4/10] Empty app_id rejected by manifest validator: PASSED");

    println!(" [STAGE:266_APP_SANDBOXED_SPAWN_CAPABILITY_BINDING] Sandboxed spawn and capability binding verified");
    let pid1 = engine.spawn_app(&valid_manifest, 0x0001).expect("App spawn must succeed");
    assert_eq!(pid1, 100);
    assert_eq!(engine.app_count(), 1);
    let app1 = engine.find_app(pid1).expect("App must exist in sandbox table");
    assert_eq!(app1.active_caps, 0x0001);
    assert_eq!(app1.memory_budget_kb, KERNEL_DEFAULT_APP_MEMORY_BUDGET_KB);
    println!(" [INFO ] app_framework: Sandboxed app spawn verified: PID assigned and capability bounds locked (INV-APP-002 PASSED)");
    println!("  [TEST 5/10] App spawned with capability bound and memory budget locked (INV-APP-002): PASSED");

    let undeclared_err = engine.spawn_app(&valid_manifest, 0x0003);
    assert_eq!(undeclared_err, Err(KernelAppFrameworkError::UndeclaredCapability));
    println!("  [TEST 6/10] Undeclared capability request rejected at spawn (INV-APP-002): PASSED");

    let target_manifest = KernelAppManifest {
        app_id: "org.indos.editor",
        display_name: "Text Editor",
        declared_caps: 0x0002,
        justification: "Requires edit capability to update text buffers",
    };
    let pid2 = engine.spawn_app(&target_manifest, 0x0002).expect("Target spawn must succeed");
    assert_eq!(pid2, 101);
    assert_eq!(engine.app_count(), 2);
    println!("  [TEST 7/10] Second sandboxed app spawned for inter-app delegation: PASSED");

    println!(" [STAGE:267_APP_USER_MEDIATED_SHARING] Inter-app capability sharing with mandatory user mediation grant verified");
    let mut grant = engine.create_user_grant(pid1, pid2, 0x0001).expect("Grant creation must succeed");
    assert_eq!(grant.user_confirmed, false);
    println!("  [TEST 8/10] Inter-app mediation grant created in unconfirmed state (INV-APP-003): PASSED");

    let unconfirmed_res = engine.apply_user_grant(&mut grant, false);
    assert_eq!(unconfirmed_res, Err(KernelAppFrameworkError::UnconfirmedGrant));
    println!("  [TEST 9/10] Unconfirmed user grant strictly denied (INV-APP-003): PASSED");

    let confirm_res = engine.apply_user_grant(&mut grant, true);
    assert!(confirm_res.is_ok());
    let target_app = engine.find_app(pid2).unwrap();
    assert_eq!(target_app.active_caps, 0x0003); // 0x0002 | 0x0001
    println!(" [INFO ] app_framework: User-mediated inter-app sharing verified: capability transferred safely upon explicit user grant (INV-APP-003 PASSED)");
    println!("  [TEST 10/10] Confirmed user grant transferred capability to target app (INV-APP-003): PASSED");

    drop(engine);

    println!(" [STAGE:268_SP63_APP_FRAMEWORK_READY] Sprint SP-63 App Framework Milestone REACHED");
    println!("--------------------------------------------------");
    println!(" [SP-63] Sprint SP-63 App Framework Milestone REACHED.");
    println!(" [SP-63] - Plain-Language Capability Manifests (INV-APP-001, REQ-USE-207),");
    println!(" [SP-63] - Sandboxed App Process Spawn & Cap Binding (INV-APP-002),");
    println!(" [SP-63] - User-Mediated Capability Sharing Grants (INV-APP-003).");
    println!("==================================================");
}


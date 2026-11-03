//! Generic Process Lifecycle and Process Manager for IndK (SP-42)
//!
//! Provides the primary operational abstraction for creating, tracking,
//! scheduling, and reaping native userspace processes.
//!
//! Compliant with:
//! - Bible §8.8 (Processes, Scheduling & Syscalls)
//! - Bible §8.9 & §14 (Capability Namespaces & Isolation)
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

use alloc::vec::Vec;
use crate::capability::{CapRights, CapType, Capability, NAMESPACE_REGISTRY};
use crate::loader::{self, LoaderError};
use crate::mm::address_space::AddressSpace;
use crate::sync::Spinlock;
use crate::task::process::{Process, ProcessId, ProcessState, UserContext, DEFAULT_SYSCALL_MASK};
use crate::task::scheduler::{Priority, SCHEDULER};
use crate::log_info;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessError {
    Loader(LoaderError),
    OutOfMemory,
    InvalidPriority,
    ProcessNotFound,
    InvalidManifest,
    UndeclaredCapability,
}

impl From<LoaderError> for ProcessError {
    fn from(err: LoaderError) -> Self {
        ProcessError::Loader(err)
    }
}

/// Record of an exited process awaiting reaping by its parent
pub struct TerminatedProcess {
    pub pid: ProcessId,
    pub parent_pid: Option<ProcessId>,
    pub exit_code: i32,
    pub process: Option<Process>,
}

/// Global Process Manager tracking identity, parentage, and lifecycle termination
pub struct ProcessManager {
    next_pid: ProcessId,
    terminated_records: Vec<TerminatedProcess>,
    total_spawned: u64,
    total_reaped: u64,
}

impl ProcessManager {
    pub const fn new() -> Self {
        Self {
            next_pid: 1,
            terminated_records: Vec::new(),
            total_spawned: 0,
            total_reaped: 0,
        }
    }

    /// Allocates the next unique ProcessId
    pub fn allocate_pid(&mut self) -> ProcessId {
        let pid = self.next_pid;
        self.next_pid = self.next_pid.checked_add(1).unwrap_or(1);
        pid
    }

    /// Peeks at the next ProcessId to be allocated
    pub fn next_pid(&self) -> ProcessId {
        self.next_pid
    }

    /// Sets the next ProcessId counter
    pub fn set_next_pid(&mut self, next: ProcessId) {
        self.next_pid = next;
    }

    /// Resets the ProcessManager state for a clean test/runtime cycle
    pub fn reset(&mut self) {
        self.next_pid = 1;
        self.terminated_records.clear();
        self.total_spawned = 0;
        self.total_reaped = 0;
    }

    /// Records the termination of a process for subsequent reaping by its parent
    pub fn record_exit(&mut self, pid: ProcessId, parent_pid: Option<ProcessId>, exit_code: i32, process: Process) {
        // Immediately revoke outgoing capability grants upon termination (INV-APP-003)
        crate::userspace::GLOBAL_APP_FRAMEWORK.lock().revoke_grants_for_process(pid);

        self.terminated_records.push(TerminatedProcess {
            pid,
            parent_pid,
            exit_code,
            process: Some(process),
        });
        log_info!(
            "proc",
            "ProcessManager: recorded termination of PID {} (parent: {:?}, exit_code: {})",
            pid,
            parent_pid,
            exit_code
        );
    }

    /// Reaps an exited child process for a given parent.
    /// If `target_child_pid == 0`, reaps the first available terminated child of `parent_pid`.
    pub fn reap_child(
        &mut self,
        parent_pid: ProcessId,
        target_child_pid: ProcessId,
    ) -> Option<(ProcessId, i32)> {
        let idx = self.terminated_records.iter().position(|r| {
            if r.parent_pid == Some(parent_pid) {
                if target_child_pid == 0 || r.pid == target_child_pid {
                    true
                } else {
                    false
                }
            } else {
                false
            }
        })?;

        let mut rec = self.terminated_records.remove(idx);
        self.total_reaped += 1;
        let pid = rec.pid;
        let exit_code = rec.exit_code;

        // Clean up process address space and physical frames
        if let Some(mut proc) = rec.process.take() {
            proc.address_space.destroy();
        }

        // Destroy capability namespace in NAMESPACE_REGISTRY
        let mut reg = crate::capability::NAMESPACE_REGISTRY.lock();
        let mut objs = crate::object::OBJECT_TABLE.lock();
        let _ = reg.destroy_namespace(pid, Some(&mut objs));

        // Clean up sandboxed app entry & revoke capability grants (INV-APP-003 lifecycle revocation)
        crate::userspace::GLOBAL_APP_FRAMEWORK.lock().cleanup_process(pid);

        log_info!(
            "proc",
            "ProcessManager: reaped child PID {} for parent PID {} (status: {})",
            pid,
            parent_pid,
            exit_code
        );
        Some((pid, exit_code))
    }

    /// Reaps any terminated process by PID regardless of parentage (used for cleanup audits)
    pub fn reap_any(&mut self, pid: ProcessId) -> Option<i32> {
        let idx = self.terminated_records.iter().position(|r| r.pid == pid)?;
        let mut rec = self.terminated_records.remove(idx);
        self.total_reaped += 1;
        let exit_code = rec.exit_code;

        if let Some(mut proc) = rec.process.take() {
            proc.address_space.destroy();
        }

        let mut reg = crate::capability::NAMESPACE_REGISTRY.lock();
        let mut objs = crate::object::OBJECT_TABLE.lock();
        let _ = reg.destroy_namespace(pid, Some(&mut objs));

        // Clean up sandboxed app entry & revoke capability grants (INV-APP-003 lifecycle revocation)
        crate::userspace::GLOBAL_APP_FRAMEWORK.lock().cleanup_process(pid);

        Some(exit_code)
    }

    /// Returns total number of spawned processes
    pub fn total_spawned(&self) -> u64 {
        self.total_spawned
    }

    /// Returns total number of reaped processes
    pub fn total_reaped(&self) -> u64 {
        self.total_reaped
    }

    /// Returns number of pending unreaped zombie processes
    pub fn pending_reap_count(&self) -> usize {
        self.terminated_records.len()
    }
}

pub static PROCESS_MANAGER: Spinlock<ProcessManager> = Spinlock::new(ProcessManager::new());

/// Generic, reusable kernel function to spawn a native supervisor or kernel service process.
/// Internal to kernel crate (pub(crate)) to ensure untrusted callers must use manifest-gated APIs.
pub(crate) fn spawn_process(
    name: &'static str,
    indbin_image: &[u8],
    priority: Priority,
    parent_pid: Option<ProcessId>,
) -> Result<ProcessId, ProcessError> {
    let pid = PROCESS_MANAGER.lock().allocate_pid();
    let asid = pid as u16;

    // 1. Create per-process address space (4KB granule, hardware ASID)
    let mut address_space = AddressSpace::new(asid).map_err(|_| ProcessError::OutOfMemory)?;

    // 2. Load INDBIN image into user address space
    let (entry_point, stack_top) = loader::load_indbin(&mut address_space, indbin_image)?;

    // 3. Initialize EL0 user execution context
    let mut context = UserContext::empty();
    context.elr_el1 = entry_point as u64;
    context.sp_el0 = stack_top as u64;
    context.spsr_el1 = 0x0000_0000; // EL0t with unmasked interrupts

    // 4. Create capability namespace in NAMESPACE_REGISTRY
    {
        let mut reg = NAMESPACE_REGISTRY.lock();
        if reg.find_namespace_idx(pid).is_none() {
            let badge_mask = 0x00FF_FFFF_0000_0000 | (pid as u64);
            let _ = reg.create_namespace(pid, badge_mask);
        }
    }

    // 5. Build process control block (PCB)
    let mut proc = Process {
        pid,
        parent_pid,
        name,
        state: ProcessState::Ready,
        priority,
        address_space,
        context,
        exit_code: None,
        cap_table: crate::capability::CapTable::new(),
        syscall_mask: DEFAULT_SYSCALL_MASK,
        is_sandboxed: false,
    };

    // 6. Grant default console capability so user process can use SYS_WRITE
    let console_cap = Capability::new(
        CapType::Device(0),
        CapRights::READ.union(CapRights::WRITE).union(CapRights::CALL),
        (pid as u64) | 0x0001_0000,
    );
    let _ = proc.cap_table.insert(console_cap);
    if let Ok(ns) = NAMESPACE_REGISTRY.lock().get_mut(pid) {
        let _ = ns.table.insert(console_cap);
    }

    // 7. Enqueue into scheduler
    SCHEDULER.lock().add_process(proc, priority);
    PROCESS_MANAGER.lock().total_spawned += 1;

    log_info!(
        "proc",
        "spawn_process: created PID {} ('{}', priority: {:?}, parent: {:?}, ASID: {})",
        pid,
        name,
        priority,
        parent_pid,
        asid
    );

    Ok(pid)
}

/// Spawns a sandboxed native application process under strict manifest capability bounds.
///
/// Security & Architectural Invariants:
/// - INV-APP-001 (REQ-USE-207): Manifest must declare plain-language justification for all non-zero capabilities.
///   Missing or empty justification fails closed before process creation.
/// - INV-APP-002: Binds exact capability mask and memory quota. Attempting to acquire undeclared capabilities
///   is strictly rejected before PID allocation or address space mapping.
/// - INV-APP-003: Inter-app capability sharing is mediated through explicit user grants, revoked upon termination.
pub fn spawn_application_process(
    manifest: &crate::userspace::KernelAppManifest,
    requested_caps: u64,
    indbin_image: &[u8],
    priority: Priority,
    parent_pid: Option<ProcessId>,
) -> Result<ProcessId, ProcessError> {
    // 1. Validate manifest before process creation (INV-APP-001)
    {
        let engine = crate::userspace::GLOBAL_APP_FRAMEWORK.lock();
        if engine.validate_manifest(manifest).is_err() {
            return Err(ProcessError::InvalidManifest);
        }
        // 2. Reject undeclared capabilities before process creation (INV-APP-002)
        if (requested_caps & !manifest.declared_caps) != 0 {
            return Err(ProcessError::UndeclaredCapability);
        }
    }

    // 3. Pre-allocation structural and bounds verification of the application binary
    crate::loader::validate_indbin(indbin_image).map_err(ProcessError::Loader)?;

    // 4. Allocate PID and ASID
    let pid = PROCESS_MANAGER.lock().allocate_pid();
    let asid = pid as u16;

    // 5. Create per-process address space and bind strict memory quota (INV-MEM-001, INV-APP-002)
    let mut address_space = AddressSpace::new(asid).map_err(|_| ProcessError::OutOfMemory)?;
    address_space.set_quota_kb(crate::userspace::KERNEL_DEFAULT_APP_MEMORY_BUDGET_KB);

    // 6. Load INDBIN image into user address space; clean up on failure
    let (entry_point, stack_top) = match loader::load_indbin(&mut address_space, indbin_image) {
        Ok(res) => res,
        Err(err) => {
            address_space.destroy();
            return Err(ProcessError::Loader(err));
        }
    };

    // 7. Initialize EL0 user execution context
    let mut context = UserContext::empty();
    context.elr_el1 = entry_point as u64;
    context.sp_el0 = stack_top as u64;
    context.spsr_el1 = 0x0000_0000; // EL0t with unmasked interrupts

    // 8. Create capability namespace in NAMESPACE_REGISTRY
    {
        let mut reg = NAMESPACE_REGISTRY.lock();
        if reg.find_namespace_idx(pid).is_none() {
            let badge_mask = 0x00FF_FFFF_0000_0000 | (pid as u64);
            let _ = reg.create_namespace(pid, badge_mask);
        }
    }

    // 9. Build restricted syscall mask based on requested capabilities
    // Base mask: yield (0), write/console (1), exit (2), getpid (3), sched_hint (4), waitpid (10)
    let mut syscall_mask: u64 = (1 << 0) | (1 << 1) | (1 << 2) | (1 << 3) | (1 << 4) | (1 << 10);
    if (requested_caps & 0x01) != 0 { // CORE_CAP_READ
        syscall_mask |= 1 << 12; // SYS_POLICY_QUERY
    }
    if (requested_caps & 0x04) != 0 { // CORE_CAP_IPC
        syscall_mask |= (1 << 7) | (1 << 8) | (1 << 9); // SYS_IPC_SEND, RECV, CALL
    }

    // 10. Build Process Control Block (PCB) with restricted syscall mask
    let mut proc = Process {
        pid,
        parent_pid,
        name: manifest.display_name,
        state: ProcessState::Ready,
        priority,
        address_space,
        context,
        exit_code: None,
        cap_table: crate::capability::CapTable::new(),
        syscall_mask,
        is_sandboxed: true,
    };

    // 11. Mint object capabilities corresponding to requested & declared rights
    let console_cap = Capability::new(
        CapType::Device(0),
        CapRights::READ.union(CapRights::WRITE).union(CapRights::CALL),
        (pid as u64) | 0x0001_0000,
    );
    let _ = proc.cap_table.insert(console_cap);
    if (requested_caps & 0x01) != 0 { // CORE_CAP_READ
        let read_cap = Capability::new(
            CapType::File(1),
            CapRights::READ,
            (pid as u64) | 0x0100_0000,
        );
        let _ = proc.cap_table.insert(read_cap);
    }
    if (requested_caps & 0x02) != 0 { // CORE_CAP_WRITE
        let write_cap = Capability::new(
            CapType::File(1),
            CapRights::WRITE,
            (pid as u64) | 0x0200_0000,
        );
        let _ = proc.cap_table.insert(write_cap);
    }
    if (requested_caps & 0x04) != 0 { // CORE_CAP_IPC
        let ipc_cap = Capability::new(
            CapType::Endpoint(pid),
            CapRights::READ.union(CapRights::WRITE).union(CapRights::CALL),
            (pid as u64) | 0x0400_0000,
        );
        let _ = proc.cap_table.insert(ipc_cap);
    }

    // Mirror capabilities to NAMESPACE_REGISTRY
    if let Some(mut reg) = NAMESPACE_REGISTRY.try_lock() {
        if let Ok(ns) = reg.get_mut(pid) {
            let _ = ns.table.insert(console_cap);
            if (requested_caps & 0x01) != 0 {
                let _ = ns.table.insert(Capability::new(CapType::File(1), CapRights::READ, (pid as u64) | 0x0100_0000));
            }
            if (requested_caps & 0x02) != 0 {
                let _ = ns.table.insert(Capability::new(CapType::File(1), CapRights::WRITE, (pid as u64) | 0x0200_0000));
            }
            if (requested_caps & 0x04) != 0 {
                let _ = ns.table.insert(Capability::new(CapType::Endpoint(pid), CapRights::READ.union(CapRights::WRITE).union(CapRights::CALL), (pid as u64) | 0x0400_0000));
            }
        }
    }

    // 12. Register within sandboxed app table with bound capabilities & memory budget
    {
        let mut engine = crate::userspace::GLOBAL_APP_FRAMEWORK.lock();
        if let Err(_) = engine.register_running_app(
            pid,
            manifest.app_id,
            manifest.declared_caps,
            requested_caps,
            crate::userspace::KERNEL_DEFAULT_APP_MEMORY_BUDGET_KB,
        ) {
            proc.address_space.destroy();
            return Err(ProcessError::OutOfMemory);
        }
    }

    // 13. Enqueue into scheduler
    SCHEDULER.lock().add_process(proc, priority);
    PROCESS_MANAGER.lock().total_spawned += 1;

    log_info!(
        "proc",
        "spawn_application_process: created PID {} ('{}', priority: {:?}, parent: {:?}, ASID: {}, caps: 0x{:04x})",
        pid,
        manifest.display_name,
        priority,
        parent_pid,
        asid,
        requested_caps
    );

    Ok(pid)
}

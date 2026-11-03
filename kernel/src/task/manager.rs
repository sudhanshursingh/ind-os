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

/// Generic, reusable kernel function to spawn a native process from an INDBIN executable.
///
/// Allocates PID, creates a per-process 4KB address space with hardware ASID binding,
/// loads segments, initializes EL0 UserContext, sets up a capability namespace,
/// and enqueues the process into the multi-level priority scheduler.
pub fn spawn_process(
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

    // 3. Delegate to core process creation
    let pid = spawn_process(manifest.display_name, indbin_image, priority, parent_pid)?;

    // 4. Register within sandboxed app table with bound capabilities & memory budget
    {
        let mut engine = crate::userspace::GLOBAL_APP_FRAMEWORK.lock();
        let _ = engine.register_running_app(
            pid,
            manifest.app_id,
            requested_caps,
            crate::userspace::KERNEL_DEFAULT_APP_MEMORY_BUDGET_KB,
        );
    }

    Ok(pid)
}

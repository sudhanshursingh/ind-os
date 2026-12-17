//! Generic Process Lifecycle and Process Manager for IndK (`M4` Complete)
//!
//! Provides process creation, COW fork, parent-child exit tracking,
//! orphaned child cleanup, and capability namespace setup.

use alloc::vec::Vec;
use crate::capability::{CapRights, CapType, Capability, NAMESPACE_REGISTRY};
use crate::loader::{self, LoaderError};
use crate::mm::address_space::AddressSpace;
use crate::sync::{LockRank, Spinlock};
use crate::task::process::{
    IpcBlockState, Process, ProcessId, ProcessState, UserContext, DEFAULT_SYSCALL_MASK,
};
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

/// Record of an exited process awaiting reaping by its parent (or `reap_any` for `parent_pid == None`)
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

    pub fn allocate_pid(&mut self) -> ProcessId {
        let pid = self.next_pid;
        self.next_pid = self.next_pid.checked_add(1).unwrap_or(1);
        if self.next_pid == 0 {
            self.next_pid = 1;
        }
        pid
    }

    pub fn next_pid(&self) -> ProcessId {
        self.next_pid
    }

    pub fn set_next_pid(&mut self, next: ProcessId) {
        self.next_pid = next.max(1);
    }

    pub fn reset(&mut self) {
        self.next_pid = 1;
        self.terminated_records.clear();
        self.total_spawned = 0;
        self.total_reaped = 0;
    }

    /// Records termination of a process.
    /// If the process was marked orphaned (`parent_pid == Some(0)`), reclaims it immediately.
    pub fn record_exit(
        &mut self,
        pid: ProcessId,
        parent_pid: Option<ProcessId>,
        exit_code: i32,
        mut process: Process,
    ) {
        if parent_pid == Some(0) {
            process.address_space.destroy();
            let mut reg = crate::capability::NAMESPACE_REGISTRY.lock_irqsave();
            let mut objs = crate::object::OBJECT_TABLE.lock_irqsave();
            let _ = reg.destroy_namespace(pid, Some(&mut objs));
            self.total_reaped += 1;
            return;
        }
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
            r.parent_pid == Some(parent_pid) && (target_child_pid == 0 || r.pid == target_child_pid)
        })?;

        let mut rec = self.terminated_records.remove(idx);
        self.total_reaped += 1;
        let pid = rec.pid;
        let exit_code = rec.exit_code;

        if let Some(mut proc) = rec.process.take() {
            proc.address_space.destroy();
        }

        let mut reg = crate::capability::NAMESPACE_REGISTRY.lock_irqsave();
        let mut objs = crate::object::OBJECT_TABLE.lock_irqsave();
        let _ = reg.destroy_namespace(pid, Some(&mut objs));

        log_info!(
            "proc",
            "ProcessManager: reaped child PID {} for parent PID {} (status: {})",
            pid,
            parent_pid,
            exit_code
        );
        Some((pid, exit_code))
    }

    /// Reaps any exited zombie children whose parent (`dead_parent_pid`) just exited.
    pub fn reap_orphaned_zombies(&mut self, dead_parent_pid: ProcessId) -> usize {
        let mut reaped = 0usize;
        let mut i = 0usize;
        while i < self.terminated_records.len() {
            if self.terminated_records[i].parent_pid == Some(dead_parent_pid) {
                let mut rec = self.terminated_records.remove(i);
                self.total_reaped += 1;
                reaped += 1;
                let child_pid = rec.pid;
                if let Some(mut proc) = rec.process.take() {
                    proc.address_space.destroy();
                }
                let mut reg = crate::capability::NAMESPACE_REGISTRY.lock_irqsave();
                let mut objs = crate::object::OBJECT_TABLE.lock_irqsave();
                let _ = reg.destroy_namespace(child_pid, Some(&mut objs));
            } else {
                i += 1;
            }
        }
        reaped
    }

    /// Records an OOM kill tombstone (`process: None`, `exit_code: -9`) after immediate RAM reclamation.
    pub fn record_oom_kill(&mut self, pid: ProcessId, parent_pid: Option<ProcessId>, exit_code: i32) {
        self.total_reaped += 1;
        if let Some(ppid) = parent_pid {
            if ppid != 0 {
                self.terminated_records.push(TerminatedProcess {
                    pid,
                    parent_pid: Some(ppid),
                    exit_code,
                    process: None,
                });
            }
        }
        let mut reg = crate::capability::NAMESPACE_REGISTRY.lock_irqsave();
        let mut objs = crate::object::OBJECT_TABLE.lock_irqsave();
        let _ = reg.destroy_namespace(pid, Some(&mut objs));
    }

    /// Reaps any terminated process by PID regardless of parentage
    pub fn reap_any(&mut self, pid: ProcessId) -> Option<i32> {
        let idx = self.terminated_records.iter().position(|r| r.pid == pid)?;
        let mut rec = self.terminated_records.remove(idx);
        self.total_reaped += 1;
        let exit_code = rec.exit_code;

        if let Some(mut proc) = rec.process.take() {
            proc.address_space.destroy();
        }

        let mut reg = crate::capability::NAMESPACE_REGISTRY.lock_irqsave();
        let mut objs = crate::object::OBJECT_TABLE.lock_irqsave();
        let _ = reg.destroy_namespace(pid, Some(&mut objs));

        Some(exit_code)
    }

    pub fn has_zombie_for_parent(&self, parent_pid: ProcessId, target_child_pid: ProcessId) -> bool {
        self.terminated_records.iter().any(|r| {
            r.parent_pid == Some(parent_pid)
                && (target_child_pid == 0 || r.pid == target_child_pid)
        })
    }

    pub fn total_spawned(&self) -> u64 {
        self.total_spawned
    }

    pub fn record_spawn(&mut self) {
        self.total_spawned += 1;
    }

    pub fn total_reaped(&self) -> u64 {
        self.total_reaped
    }

    pub fn pending_reap_count(&self) -> usize {
        self.terminated_records.len()
    }
}

pub static PROCESS_MANAGER: Spinlock<ProcessManager> =
    Spinlock::new_ranked(ProcessManager::new(), LockRank::ProcessManager, true);

/// Generic kernel function to spawn a native supervisor or service process.
pub(crate) fn spawn_process(
    name: &'static str,
    indbin_image: &[u8],
    priority: Priority,
    parent_pid: Option<ProcessId>,
) -> Result<ProcessId, ProcessError> {
    spawn_process_configured(name, indbin_image, priority, parent_pid, |_| {})
}

/// Spawns an EL0 INDBIN process and applies initial capabilities & boot args prior to scheduling.
pub(crate) fn spawn_process_configured<F>(
    name: &'static str,
    indbin_image: &[u8],
    priority: Priority,
    parent_pid: Option<ProcessId>,
    configure: F,
) -> Result<ProcessId, ProcessError>
where
    F: FnOnce(&mut Process),
{
    let pid = PROCESS_MANAGER.lock_irqsave().allocate_pid();

    let mut address_space = AddressSpace::new_alloc_asid().map_err(|_| ProcessError::OutOfMemory)?;
    let asid = address_space.asid();

    let (entry_point, stack_top) = match loader::load_indbin(&mut address_space, indbin_image) {
        Ok(res) => res,
        Err(e) => {
            address_space.destroy();
            return Err(e.into());
        }
    };

    let mut context = UserContext::empty();
    context.elr_el1 = entry_point as u64;
    context.sp_el0 = stack_top as u64;
    context.spsr_el1 = 0x0000_0000;

    {
        let mut reg = NAMESPACE_REGISTRY.lock_irqsave();
        if reg.find_namespace_idx(pid).is_none() {
            let badge_mask = 0x00FF_FFFF_0000_0000 | (pid as u64);
            let _ = reg.create_namespace(pid, badge_mask);
        }
    }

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
        ipc_seq: 0,
        ipc_block_state: IpcBlockState::None,
        ipc_deadline_tick: None,
        reply_target: None,
        cpu_affinity: 0xFF,
        last_cpu: 0,
    };

    let console_cap = Capability::new(
        CapType::Device(0),
        CapRights::READ.union(CapRights::WRITE).union(CapRights::CALL),
        (pid as u64) | 0x0001_0000,
    );
    let _ = proc.cap_table.insert(console_cap);
    if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(pid) {
        let _ = ns.table.insert(console_cap);
    }

    configure(&mut proc);

    SCHEDULER.lock_irqsave().add_process(proc, priority);
    PROCESS_MANAGER.lock_irqsave().total_spawned += 1;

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

/// Clones non-`Process` capability slots from `parent` to `child` preserving exact slot indices & generations,
/// linking CDT lineage (`parent_pid`, `parent_handle`) and retaining underlying `ShmObject`/`KObject` refcounts.
pub(crate) fn clone_fork_capabilities(parent: &Process, child: &mut Process) {
    let mut shm_to_retain = Vec::new();
    let mut obj_to_retain = Vec::new();
    for slot_idx in 0..crate::capability::MAX_CAPABILITIES {
        let slot = parent.cap_table.slots[slot_idx];
        if !slot.is_valid {
            continue;
        }
        let gen = parent.cap_table.generations[slot_idx];
        let parent_handle = crate::capability::make_cap_handle(slot_idx, gen);
        let mut cloned = slot;
        match cloned.cap_type {
            CapType::Empty | CapType::Process(_) => continue,
            CapType::Shm(shm_id) => shm_to_retain.push(shm_id),
            CapType::Object(kobj_id) => obj_to_retain.push(kobj_id),
            _ => {}
        }
        cloned.parent_slot = None;
        cloned.parent_pid = Some(parent.pid);
        cloned.parent_handle = Some(parent_handle);
        child.cap_table.generations[slot_idx] = gen;
        child.cap_table.slots[slot_idx] = cloned;
    }

    if !shm_to_retain.is_empty() {
        let mut shm = crate::mm::SHM_REGISTRY.lock_irqsave();
        for shm_id in shm_to_retain {
            let _ = shm.retain_cap(shm_id);
        }
    }
    if !obj_to_retain.is_empty() {
        let mut objs = crate::object::OBJECT_TABLE.lock_irqsave();
        for kobj_id in obj_to_retain {
            let _ = objs.retain(kobj_id);
        }
    }
}

/// Forks an existing runnable/scheduled parent process into a Copy-on-Write child process (`M3`/`M4`).
/// Returns newly allocated child PID on success, cleanly rolling back on OOM without leaking frames or ASIDs.
pub fn fork_process_cow(
    parent_pid: ProcessId,
    child_name: &'static str,
) -> Result<ProcessId, ProcessError> {
    let child_pid = PROCESS_MANAGER.lock_irqsave().allocate_pid();

    let child = {
        let mut sched = SCHEDULER.lock_irqsave();
        let parent = if let Some(cur) = sched.current_process_mut() {
            if cur.pid == parent_pid {
                Some(cur)
            } else {
                sched.find_process_mut(parent_pid)
            }
        } else {
            sched.find_process_mut(parent_pid)
        };
        let Some(p) = parent else {
            return Err(ProcessError::ProcessNotFound);
        };
        let mut cloned = p
            .fork_cow(child_pid, child_name)
            .map_err(|_| ProcessError::OutOfMemory)?;
        clone_fork_capabilities(p, &mut cloned);
        cloned
    };

    {
        let mut reg = NAMESPACE_REGISTRY.lock_irqsave();
        if reg.find_namespace_idx(child_pid).is_none() {
            let badge_mask = 0x00FF_FFFF_0000_0000 | (child_pid as u64);
            let _ = reg.create_namespace(child_pid, badge_mask);
        }
        if let Ok(ns) = reg.get_mut(child_pid) {
            ns.table = child.cap_table;
        }
    }

    let prio = child.priority;
    let asid = child.address_space.asid();
    SCHEDULER.lock_irqsave().add_process(child, prio);
    PROCESS_MANAGER.lock_irqsave().total_spawned += 1;

    log_info!(
        "proc",
        "fork_process_cow: forked child PID {} ('{}') from parent PID {} (ASID: {})",
        child_pid,
        child_name,
        parent_pid,
        asid
    );

    Ok(child_pid)
}

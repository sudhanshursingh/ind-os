//! Preemptive Multi-Level Priority Scheduler for IndK (`M4` Complete)
//! Implements priority classes, run queues, preemption quantum tracking,
//! blocking/timeout wakeup, resource cleanup on exit, and idle task support.

use alloc::vec::Vec;
use crate::capability::CapType;
use crate::log_info;
use crate::sync::{LockRank, Spinlock};
use crate::task::process::{IpcBlockState, Process, ProcessId, ProcessState, UserContext};

pub const DEFAULT_TIME_QUANTUM_TICKS: usize = 1; // 1 tick = 10ms at 100 Hz
pub const MAX_PRIORITY_LEVELS: usize = 5;

/// Outcome of blocking or exiting the currently running process
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockScheduleOutcome {
    /// Another runnable process was selected and loaded into `current_ctx`
    Switched,
    /// No runnable process exists, but blocked processes remain waiting; enter kernel idle
    WaitIdle,
    /// Neither runnable nor blocked processes remain; scheduler cycle complete
    NoProcessesLeft,
}

/// Scheduler Priority Classes (INDOS-SPEC-SCHED-01 §2)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Idle = 0,
    BatchIntelligence = 1,
    Normal = 2,
    Interactive = 3,
    Realtime = 4,
}

impl Priority {
    pub const REALTIME_HARDWARE: Self = Self::Realtime;
    pub const INTERACTIVE_USER: Self = Self::Interactive;
    pub const NORMAL_SERVICES: Self = Self::Normal;
    pub const BATCH_INTELLIGENCE: Self = Self::BatchIntelligence;
    pub const IDLE: Self = Self::Idle;

    pub fn as_usize(self) -> usize {
        self as usize
    }
}

/// Advisory scheduling hints (INDOS-SPEC-SCHED-01 §3 & Bible §8.8)
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchedHint {
    YieldNow = 0,
    LatencySensitive = 1,
    ThroughputOriented = 2,
    BackgroundWork = 3,
    AiInferenceBoost = 4,
}

impl SchedHint {
    pub fn from_u32(val: u32) -> Option<Self> {
        match val {
            0 => Some(Self::YieldNow),
            1 => Some(Self::LatencySensitive),
            2 => Some(Self::ThroughputOriented),
            3 => Some(Self::BackgroundWork),
            4 => Some(Self::AiInferenceBoost),
            _ => None,
        }
    }
}

fn release_orphaned_cap_refs(cap: crate::capability::Capability) {
    match cap.cap_type {
        CapType::Shm(shm_id) => {
            let _ = crate::mm::SHM_REGISTRY.lock_irqsave().release_cap(shm_id);
        }
        CapType::Object(kobj_id) => {
            let _ = crate::object::OBJECT_TABLE.lock_irqsave().release(kobj_id);
        }
        _ => {}
    }
}

#[inline(always)]
fn current_sched_cpu_slot() -> usize {
    #[cfg(all(target_arch = "aarch64", target_os = "none"))]
    {
        crate::arch::aarch64::percpu::current_cpu_id() % crate::smp::MAX_CPUS
    }
    #[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
    {
        0
    }
}

/// Preemptive Multi-Level Priority Scheduler (SMP multicore-safe)
pub struct Scheduler {
    /// Separate run queues for each priority class (highest priority = Realtime = 4)
    run_queues: [Vec<Process>; MAX_PRIORITY_LEVELS],
    /// Processes blocked waiting on synchronous IPC, notifications, reply, or child exit
    blocked_queue: Vec<Process>,
    current: [Option<Process>; crate::smp::MAX_CPUS],
    ticks_remaining: [usize; crate::smp::MAX_CPUS],
    total_context_switches: u64,
    total_preemptions: u64,
    total_yields: u64,
    total_hints_received: u64,
    total_idle_entries: u64,
    total_idle_wakeups: u64,
}

impl Scheduler {
    pub const fn new() -> Self {
        Self {
            run_queues: [
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            ],
            blocked_queue: Vec::new(),
            current: [const { None }; crate::smp::MAX_CPUS],
            ticks_remaining: [DEFAULT_TIME_QUANTUM_TICKS; crate::smp::MAX_CPUS],
            total_context_switches: 0,
            total_preemptions: 0,
            total_yields: 0,
            total_hints_received: 0,
            total_idle_entries: 0,
            total_idle_wakeups: 0,
        }
    }

    pub fn add_process(&mut self, mut process: Process, priority: Priority) {
        process.priority = priority;
        process.state = ProcessState::Ready;
        let aff = process.cpu_affinity;
        self.run_queues[priority.as_usize()].push(process);
        #[cfg(all(not(test), target_os = "none"))]
        if crate::smp::is_smp_sched_active() {
            let cur_cpu = current_sched_cpu_slot();
            let online = crate::smp::hw_online_cpu_mask();
            if let Some(target_cpu) = self.idle_cpu_for_affinity(aff, cur_cpu, online) {
                crate::smp::ipi::send_hw_reschedule_ipi(cur_cpu as u8, target_cpu as u8);
            }
        }
        #[cfg(not(all(not(test), target_os = "none")))]
        let _ = aff;
    }

    pub fn pick_first(&mut self) -> Option<Process> {
        self.pick_next_for_cpu(current_sched_cpu_slot())
    }

    pub fn pick_first_for_cpu(&mut self, cpu: usize) -> Option<Process> {
        self.pick_next_for_cpu(cpu % crate::smp::MAX_CPUS)
    }

    pub fn current_process(&self) -> Option<&Process> {
        self.current[current_sched_cpu_slot()].as_ref()
    }

    pub fn current_process_mut(&mut self) -> Option<&mut Process> {
        self.current[current_sched_cpu_slot()].as_mut()
    }

    pub fn set_current(&mut self, proc: Option<Process>) {
        self.current[current_sched_cpu_slot()] = proc;
    }

    pub fn take_current(&mut self) -> Option<Process> {
        self.current[current_sched_cpu_slot()].take()
    }

    pub fn has_other_cpu_running(&self, cpu: usize) -> bool {
        let me = cpu % crate::smp::MAX_CPUS;
        self.current
            .iter()
            .enumerate()
            .any(|(i, c)| i != me && c.is_some())
    }

    pub fn has_queued_ready(&self) -> bool {
        self.run_queues.iter().any(|q| !q.is_empty())
    }

    pub fn idle_cpu_for_affinity(
        &self,
        affinity_mask: u8,
        exclude_cpu: usize,
        online_mask: u8,
    ) -> Option<usize> {
        for c in 0..crate::smp::MAX_CPUS {
            if c != exclude_cpu
                && (online_mask & (1u8 << c)) != 0
                && (affinity_mask & (1u8 << c)) != 0
                && self.current[c].is_none()
            {
                return Some(c);
            }
        }
        None
    }

    /// Looks up a process mutably by PID across all CPUs' active, ready, and blocked queues
    pub fn find_process_mut(&mut self, pid: ProcessId) -> Option<&mut Process> {
        for cur_opt in self.current.iter_mut() {
            if let Some(ref mut cur) = cur_opt {
                if cur.pid == pid {
                    return Some(cur);
                }
            }
        }
        for q in self.run_queues.iter_mut() {
            for proc in q.iter_mut() {
                if proc.pid == pid {
                    return Some(proc);
                }
            }
        }
        for proc in self.blocked_queue.iter_mut() {
            if proc.pid == pid {
                return Some(proc);
            }
        }
        None
    }

    pub fn visit_all_processes_mut<F>(&mut self, mut f: F)
    where
        F: FnMut(&mut Process),
    {
        for cur_opt in self.current.iter_mut() {
            if let Some(ref mut cur) = cur_opt {
                f(cur);
            }
        }
        for q in self.run_queues.iter_mut() {
            for proc in q.iter_mut() {
                f(proc);
            }
        }
        for proc in self.blocked_queue.iter_mut() {
            f(proc);
        }
    }

    pub fn revoke_capability_by_badge(&mut self, pid: ProcessId, badge: u64) -> usize {
        if let Some(proc) = self.find_process_mut(pid) {
            proc.cap_table.revoke_by_badge(badge)
        } else {
            0
        }
    }

    pub fn has_ready_processes(&self) -> bool {
        self.run_queues.iter().any(|q| !q.is_empty())
            || self.current.iter().any(|c| c.is_some())
    }

    pub fn has_blocked_processes(&self) -> bool {
        !self.blocked_queue.is_empty()
    }

    pub fn blocked_count(&self) -> usize {
        self.blocked_queue.len()
    }

    pub fn has_live_child_for_parent(
        &self,
        parent_pid: ProcessId,
        target_child_pid: ProcessId,
    ) -> bool {
        let matches = |p: &Process| {
            !p.is_exited()
                && p.parent_pid == Some(parent_pid)
                && (target_child_pid == 0 || p.pid == target_child_pid)
        };
        for cur_opt in self.current.iter() {
            if let Some(ref cur) = cur_opt {
                if matches(cur) {
                    return true;
                }
            }
        }
        for q in &self.run_queues {
            if q.iter().any(matches) {
                return true;
            }
        }
        self.blocked_queue.iter().any(matches)
    }

    /// Parks active process into `blocked_queue` and dispatches next ready process or signals idle.
    pub fn block_current_and_schedule(
        &mut self,
        current_ctx: &mut UserContext,
    ) -> BlockScheduleOutcome {
        let cpu = current_sched_cpu_slot();
        if let Some(mut prev) = self.current[cpu].take() {
            prev.context = *current_ctx;
            prev.state = ProcessState::Blocked;
            self.blocked_queue.push(prev);
        }

        if let Some(mut next) = self.pick_next_for_cpu(cpu) {
            next.state = ProcessState::Running;
            next.last_cpu = cpu as u8;
            next.address_space.activate();
            *current_ctx = next.context;
            log_info!(
                "sched",
                "Context switch (block): activating PID {} ('{}', priority: {:?})",
                next.pid,
                next.name,
                next.priority
            );
            self.current[cpu] = Some(next);
            self.ticks_remaining[cpu] = DEFAULT_TIME_QUANTUM_TICKS;
            self.total_context_switches += 1;
            BlockScheduleOutcome::Switched
        } else {
            crate::mm::address_space::deactivate_current_cpu_ttbr0();
            if self.blocked_queue.is_empty()
                && !self.has_other_cpu_running(cpu)
                && !self.has_queued_ready()
            {
                BlockScheduleOutcome::NoProcessesLeft
            } else {
                BlockScheduleOutcome::WaitIdle
            }
        }
    }

    /// Attempts to switch directly from idle into a ready process.
    pub fn dispatch_next_from_idle(&mut self, current_ctx: &mut UserContext) -> bool {
        let cpu = current_sched_cpu_slot();
        if self.current[cpu].is_some() {
            return true;
        }
        if let Some(mut next) = self.pick_next_for_cpu(cpu) {
            next.state = ProcessState::Running;
            next.last_cpu = cpu as u8;
            next.address_space.activate();
            *current_ctx = next.context;
            self.current[cpu] = Some(next);
            self.ticks_remaining[cpu] = DEFAULT_TIME_QUANTUM_TICKS;
            self.total_context_switches += 1;
            self.total_idle_wakeups += 1;
            true
        } else {
            false
        }
    }

    pub fn record_idle_entry(&mut self) {
        self.total_idle_entries += 1;
    }

    pub fn idle_metrics(&self) -> (u64, u64) {
        (self.total_idle_entries, self.total_idle_wakeups)
    }

    /// Wakes a blocked process by PID, mutates its PCB/context cleanly, and re-enqueues it.
    pub fn wake_process<F: FnOnce(&mut Process)>(&mut self, pid: ProcessId, patch: F) -> bool {
        if let Some(idx) = self.blocked_queue.iter().position(|p| p.pid == pid) {
            let mut proc = self.blocked_queue.remove(idx);
            patch(&mut proc);
            proc.ipc_block_state = IpcBlockState::None;
            proc.ipc_deadline_tick = None;
            proc.state = ProcessState::Ready;
            let aff = proc.cpu_affinity;
            let prio = proc.priority.as_usize();
            self.run_queues[prio].push(proc);
            #[cfg(all(not(test), target_os = "none"))]
            if crate::smp::is_smp_sched_active() {
                let cur_cpu = current_sched_cpu_slot();
                let online = crate::smp::hw_online_cpu_mask();
                if let Some(target_cpu) = self.idle_cpu_for_affinity(aff, cur_cpu, online) {
                    crate::smp::ipi::send_hw_reschedule_ipi(cur_cpu as u8, target_cpu as u8);
                }
            }
            #[cfg(not(all(not(test), target_os = "none")))]
            let _ = aff;
            return true;
        }
        false
    }

    /// Cleans up all IPC queues, pending reply authorities, SHM mappings, and capability refs for `dead_proc`.
    pub fn cleanup_exiting_process_resources(&mut self, dead_proc: &mut Process) {
        let dead_pid = dead_proc.pid;

        // 1. Cancel any notification waiters held by `dead_pid` (`LockRank::NotificationRegistry = 5`)
        crate::ipc::NOTIFICATION_REGISTRY
            .lock_irqsave()
            .cancel_pid(dead_pid);

        // 2. Cancel any endpoint waiters held by `dead_pid` (`LockRank::EndpointRegistry = 6`)
        let orphaned_caps = crate::ipc::ENDPOINT_REGISTRY
            .lock_irqsave()
            .cancel_pid(dead_pid);
        for cap_opt in orphaned_caps {
            if let Some(cap) = cap_opt {
                release_orphaned_cap_refs(cap);
            }
        }

        // 3. If exiting server held an unconsumed one-shot `ReplyAuthority`, fail client cleanly with `ECONNREFUSED`
        if let Some(auth) = dead_proc.reply_target.take() {
            if let Some(pos) = self.blocked_queue.iter().position(|p| {
                p.pid == auth.client_pid
                    && matches!(
                        p.ipc_block_state,
                        IpcBlockState::WaitingForReply { seq, .. } if seq == auth.expected_seq
                    )
            }) {
                let mut client = self.blocked_queue.remove(pos);
                client.context.x[0] = crate::syscall::ECONNREFUSED as u64;
                client.context.x[1] = 0;
                client.ipc_block_state = IpcBlockState::None;
                client.ipc_deadline_tick = None;
                client.state = ProcessState::Ready;
                let prio = client.priority.as_usize();
                self.run_queues[prio].push(client);
            }
        }

        // 4. Unmap & release all SHM mappings owned by `dead_pid` (`LockRank::ShmRegistry = 7`)
        let shm_mappings = crate::mm::SHM_REGISTRY
            .lock_irqsave()
            .drain_process_mappings(dead_pid);
        for (shm_id, va, pages) in shm_mappings {
            let _ = dead_proc
                .address_space
                .unmap_user_shared_exact(va, pages.len());
            crate::mm::SHM_REGISTRY
                .lock_irqsave()
                .finish_unmap_and_maybe_destroy(shm_id, &pages);
        }

        // 5. Release capability object references in `dead_proc.cap_table` (e.g., Shm objects)
        let mut shm_caps = Vec::new();
        for slot in &mut dead_proc.cap_table.slots {
            if slot.is_valid {
                if let CapType::Shm(shm_id) = slot.cap_type {
                    shm_caps.push(shm_id);
                }
                slot.is_valid = false;
                slot.cap_type = CapType::Empty;
            }
        }
        if !shm_caps.is_empty() {
            let mut shm = crate::mm::SHM_REGISTRY.lock_irqsave();
            for shm_id in shm_caps {
                let _ = shm.release_cap(shm_id);
            }
        }

        // 5b. Close any open VFS file descriptors held by exiting process
        crate::fs::persist::vfs_close_all_for_pid(dead_pid);

        // 6. Orphaning rule: live children whose parent just exited won't leak zombies on future exit
        self.visit_all_processes_mut(|p| {
            if p.parent_pid == Some(dead_pid) {
                p.parent_pid = Some(0);
            }
        });
    }

    /// Expires any blocked processes whose finite IPC/Notification timeout deadline has elapsed.
    pub fn expire_timeouts(&mut self, now_ticks: u64) -> usize {
        let mut timed_out_pids = Vec::new();
        for p in &self.blocked_queue {
            if let Some(deadline) = p.ipc_deadline_tick {
                if now_ticks >= deadline {
                    timed_out_pids.push(p.pid);
                }
            }
        }
        if timed_out_pids.is_empty() {
            return 0;
        }

        let mut woken = 0usize;
        for pid in timed_out_pids {
            crate::ipc::NOTIFICATION_REGISTRY.lock_irqsave().cancel_pid(pid);
            let orphaned = crate::ipc::ENDPOINT_REGISTRY.lock_irqsave().cancel_pid(pid);
            for cap_opt in orphaned {
                if let Some(cap) = cap_opt {
                    release_orphaned_cap_refs(cap);
                }
            }
            if self.wake_process(pid, |p| {
                p.context.x[0] = crate::syscall::ETIMEDOUT as u64;
                p.context.x[1] = 0;
            }) {
                woken += 1;
            }
        }
        woken
    }

    fn pick_next_for_cpu(&mut self, cpu: usize) -> Option<Process> {
        let cpu_bit = 1u8 << (cpu & 7);
        for priority_idx in (0..MAX_PRIORITY_LEVELS).rev() {
            if let Some(pos) = self.run_queues[priority_idx]
                .iter()
                .position(|p| (p.cpu_affinity & cpu_bit) != 0)
            {
                return Some(self.run_queues[priority_idx].remove(pos));
            }
        }
        None
    }

    pub fn on_timer_tick(&mut self) -> bool {
        let cpu = current_sched_cpu_slot();
        if self.current[cpu].is_some() {
            if self.ticks_remaining[cpu] > 1 {
                self.ticks_remaining[cpu] -= 1;
                false
            } else {
                self.ticks_remaining[cpu] = DEFAULT_TIME_QUANTUM_TICKS;
                self.total_preemptions += 1;
                true
            }
        } else {
            false
        }
    }

    pub fn schedule_next(&mut self, current_ctx: &mut UserContext) -> bool {
        let cpu = current_sched_cpu_slot();
        if let Some(mut prev) = self.current[cpu].take() {
            if !prev.is_exited() {
                prev.context = *current_ctx;
                prev.state = ProcessState::Ready;
                let prio = prev.priority.as_usize();
                self.run_queues[prio].push(prev);
            }
        }

        if let Some(mut next) = self.pick_next_for_cpu(cpu) {
            next.state = ProcessState::Running;
            next.last_cpu = cpu as u8;
            next.address_space.activate();
            *current_ctx = next.context;
            log_info!(
                "sched",
                "Context switch: activating PID {} ('{}', priority: {:?})",
                next.pid,
                next.name,
                next.priority
            );
            self.current[cpu] = Some(next);
            self.ticks_remaining[cpu] = DEFAULT_TIME_QUANTUM_TICKS;
            self.total_context_switches += 1;
            true
        } else {
            false
        }
    }

    pub fn yield_current(&mut self, current_ctx: &mut UserContext) -> bool {
        self.total_yields += 1;
        self.schedule_next(current_ctx)
    }

    /// Process exit handler issued by `SYS_EXIT` or fault containment (`M4` full cleanup + WaitPid wake)
    pub fn exit_current(
        &mut self,
        exit_code: i32,
        current_ctx: &mut UserContext,
    ) -> BlockScheduleOutcome {
        let cpu = current_sched_cpu_slot();
        if let Some(mut cur) = self.current[cpu].take() {
            cur.address_space.deactivate_if_current();
            cur.state = ProcessState::Exited(exit_code);
            cur.exit_code = Some(exit_code);
            log_info!(
                "sched",
                "Process {} ('{}') exited with status {}",
                cur.pid,
                cur.name,
                exit_code
            );

            self.cleanup_exiting_process_resources(&mut cur);

            let pid = cur.pid;
            let parent = cur.parent_pid;

            {
                let mut pm = crate::task::manager::PROCESS_MANAGER.lock_irqsave();
                let _ = pm.reap_orphaned_zombies(pid);
                pm.record_exit(pid, parent, exit_code, cur);
            }

            // If parent is blocked waiting for this child in `SYS_WAITPID`, wake & deliver status cleanly!
            if let Some(ppid) = parent {
                if let Some(wait_pos) = self.blocked_queue.iter().position(|p| {
                    p.pid == ppid
                        && matches!(
                            p.ipc_block_state,
                            IpcBlockState::WaitPid { target_child_pid, .. }
                            if target_child_pid == 0 || target_child_pid == pid
                        )
                }) {
                    let mut pproc = self.blocked_queue.remove(wait_pos);
                    let status_va = match pproc.ipc_block_state {
                        IpcBlockState::WaitPid { out_status_va, .. } => out_status_va,
                        _ => 0,
                    };
                    if let Some((reaped_pid, code)) = crate::task::manager::PROCESS_MANAGER
                        .lock_irqsave()
                        .reap_child(ppid, pid)
                    {
                        let w_res = if status_va != 0 {
                            pproc.address_space.copy_to_user(status_va, &code.to_le_bytes())
                        } else {
                            Ok(())
                        };
                        pproc.context.x[0] = match w_res {
                            Ok(()) => reaped_pid as u64,
                            Err(e) => e as u64,
                        };
                    } else {
                        pproc.context.x[0] = 0;
                    }
                    pproc.ipc_block_state = IpcBlockState::None;
                    pproc.ipc_deadline_tick = None;
                    pproc.state = ProcessState::Ready;
                    let aff = pproc.cpu_affinity;
                    let prio = pproc.priority.as_usize();
                    self.run_queues[prio].push(pproc);
                    #[cfg(all(not(test), target_os = "none"))]
                    if crate::smp::is_smp_sched_active() {
                        let online = crate::smp::hw_online_cpu_mask();
                        if let Some(target_cpu) = self.idle_cpu_for_affinity(aff, cpu, online) {
                            crate::smp::ipi::send_hw_reschedule_ipi(cpu as u8, target_cpu as u8);
                        }
                    }
                    #[cfg(not(all(not(test), target_os = "none")))]
                    let _ = aff;
                }
            }
        }

        if let Some(mut next) = self.pick_next_for_cpu(cpu) {
            next.state = ProcessState::Running;
            next.last_cpu = cpu as u8;
            next.address_space.activate();
            *current_ctx = next.context;
            log_info!(
                "sched",
                "Context switch on exit: activating PID {} ('{}')",
                next.pid,
                next.name
            );
            self.current[cpu] = Some(next);
            self.ticks_remaining[cpu] = DEFAULT_TIME_QUANTUM_TICKS;
            self.total_context_switches += 1;
            BlockScheduleOutcome::Switched
        } else if cpu > 0 {
            // Secondary CPUs return cleanly to `secondary_cpu_idle_loop` when local queue empties
            BlockScheduleOutcome::NoProcessesLeft
        } else if self.blocked_queue.is_empty()
            && !self.has_other_cpu_running(cpu)
            && !self.has_queued_ready()
        {
            BlockScheduleOutcome::NoProcessesLeft
        } else {
            BlockScheduleOutcome::WaitIdle
        }
    }

    pub fn sched_hint(&mut self, pid: ProcessId, hint: SchedHint) {
        self.total_hints_received += 1;
        log_info!("sched", "Advisory sched_hint {:?} received for PID {}", hint, pid);
    }

    pub fn collect_process_footprints(&self, out: &mut Vec<crate::mm::oom::OomCandidate>) {
        out.clear();
        let mut push_proc = |p: &Process| {
            if !p.is_exited() {
                let footprint = p.address_space.private_frame_count() + 1;
                let immune = p.pid <= 1 || p.priority == Priority::Realtime;
                out.push(crate::mm::oom::OomCandidate::new(
                    p.pid,
                    p.priority,
                    footprint,
                    immune,
                    p.name,
                ));
            }
        };
        for cur_opt in &self.current {
            if let Some(ref cur) = cur_opt {
                push_proc(cur);
            }
        }
        for q in &self.run_queues {
            for p in q {
                push_proc(p);
            }
        }
        for p in &self.blocked_queue {
            push_proc(p);
        }
    }

    /// Terminates and extracts a process by PID for immediate OOM/fault reclamation.
    pub fn terminate_process_by_pid(
        &mut self,
        target_pid: ProcessId,
        exit_code: i32,
    ) -> Option<(Option<ProcessId>, Process)> {
        let my_cpu = current_sched_cpu_slot();
        if let Some(ref cur) = self.current[my_cpu] {
            if cur.pid == target_pid {
                let mut dead = self.current[my_cpu].take()?;
                dead.address_space.deactivate_if_current();
                dead.state = ProcessState::Exited(exit_code);
                dead.exit_code = Some(exit_code);
                self.cleanup_exiting_process_resources(&mut dead);
                if let Some(mut next) = self.pick_next_for_cpu(my_cpu) {
                    next.state = ProcessState::Running;
                    next.last_cpu = my_cpu as u8;
                    next.address_space.activate();
                    self.current[my_cpu] = Some(next);
                    self.ticks_remaining[my_cpu] = DEFAULT_TIME_QUANTUM_TICKS;
                }
                return Some((dead.parent_pid, dead));
            }
        }
        for q in &mut self.run_queues {
            if let Some(pos) = q.iter().position(|p| p.pid == target_pid) {
                let mut dead = q.remove(pos);
                dead.state = ProcessState::Exited(exit_code);
                dead.exit_code = Some(exit_code);
                self.cleanup_exiting_process_resources(&mut dead);
                return Some((dead.parent_pid, dead));
            }
        }
        if let Some(pos) = self.blocked_queue.iter().position(|p| p.pid == target_pid) {
            let mut dead = self.blocked_queue.remove(pos);
            dead.state = ProcessState::Exited(exit_code);
            dead.exit_code = Some(exit_code);
            self.cleanup_exiting_process_resources(&mut dead);
            return Some((dead.parent_pid, dead));
        }
        None
    }

    pub fn total_cow_pages(&self) -> usize {
        let mut total = 0usize;
        for cur_opt in &self.current {
            if let Some(ref cur) = cur_opt {
                total += cur.address_space.cow_page_count();
            }
        }
        for q in &self.run_queues {
            for p in q {
                total += p.address_space.cow_page_count();
            }
        }
        for p in &self.blocked_queue {
            total += p.address_space.cow_page_count();
        }
        total
    }

    pub fn metrics(&self) -> (u64, u64, u64, u64) {
        (
            self.total_context_switches,
            self.total_preemptions,
            self.total_yields,
            self.total_hints_received,
        )
    }
}

pub static SCHEDULER: Spinlock<Scheduler> =
    Spinlock::new_ranked(Scheduler::new(), LockRank::Scheduler, true);

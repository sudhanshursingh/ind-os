//! System Call Subsystem for IndK (`M4` Complete)
//! Implements hardened AArch64 Register ABI dispatch, safe user copy primitives,
//! virtual memory (`MMAP`/`MUNMAP`/`SHM_*`), process lifecycle (`FORK`/`SPAWN`/`WAITPID`),
//! synchronous & asynchronous IPC (`SEND`/`RECV`/`CALL`/`REPLY`/`NOTIFY_*`),
//! and Capability/Policy/Audit enforcement at every syscall boundary.

use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

use crate::audit::{AuditEventType, AUDIT_LOG};
use crate::capability::{
    cap_handle_index, make_cap_handle, CapHandle, CapRights, CapType, Capability,
    MAX_CAPABILITIES, NAMESPACE_REGISTRY,
};
use crate::consent::CONSENT_BROKER;
use crate::ipc::{
    IpcMessage, IpcRecvExResult, IpcSendResult, NotifyWaitResult, ENDPOINT_REGISTRY,
    NOTIFICATION_REGISTRY,
};
use crate::mm::address_space::{is_valid_user_address, AddressSpace, USER_MMAP_BASE, USER_SPACE_END};
use crate::mm::page_table::{
    phys_to_kernel_ptr, PageTableFlags, PAGE_SIZE_4K, PTE_AP_RO_USER, PTE_COW, PTE_NG, PTE_PXN,
    PTE_UXN,
};
use crate::mm::SHM_REGISTRY;
use crate::object::OBJECT_TABLE;
use crate::policy::{PolicyDecision, Resource, Subject, POLICY_ENGINE};
use crate::task::process::{IpcBlockState, ReplyAuthority};
use crate::task::{
    clone_fork_capabilities, terminate_current_process, wait_in_idle_and_dispatch,
    BlockScheduleOutcome, ProcessId, SchedHint, UserContext, CURRENT_PROCESS, PROCESS_MANAGER,
    SCHEDULER,
};
use crate::{log_info, log_warn, print};

// Standard IndK System Call Numbers (v1 ABI)
pub const SYS_YIELD: u64 = 0;
pub const SYS_WRITE: u64 = 1;
pub const SYS_EXIT: u64 = 2;
pub const SYS_GETPID: u64 = 3;
pub const SYS_SCHED_HINT: u64 = 4;
pub const SYS_CAP_MINT: u64 = 5;
pub const SYS_CAP_REVOKE: u64 = 6;
pub const SYS_IPC_SEND: u64 = 7;
pub const SYS_IPC_RECV: u64 = 8;
pub const SYS_IPC_CALL: u64 = 9;
pub const SYS_WAITPID: u64 = 10;
pub const SYS_SPAWN: u64 = 11;
pub const SYS_FB_INFO: u64 = 12;
pub const SYS_TOUCH_POLL: u64 = 13;
pub const SYS_SHM_MAP: u64 = 14;
pub const SYS_TIME_GET: u64 = 15;
pub const SYS_IPC_REPLY: u64 = 16;
pub const SYS_NOTIFY_CREATE: u64 = 17;
pub const SYS_NOTIFY_SIGNAL: u64 = 18;
pub const SYS_NOTIFY_WAIT: u64 = 19;
pub const SYS_SHM_UNMAP: u64 = 20;
pub const SYS_MMAP: u64 = 21;
pub const SYS_MUNMAP: u64 = 22;
pub const SYS_CAP_DROP: u64 = 23;
pub const SYS_SHM_CREATE: u64 = 24;
pub const SYS_FORK: u64 = 25;
pub const SYS_ENDPOINT_CREATE: u64 = 26;
pub const SYS_GETCPU: u64 = 27;
pub const SYS_FS_OPEN: u64 = 28;
pub const SYS_FS_READ: u64 = 29;
pub const SYS_FS_WRITE: u64 = 30;
pub const SYS_FS_CLOSE: u64 = 31;
pub const SYS_FS_STAT: u64 = 32;
pub const SYS_FS_MKDIR: u64 = 33;
pub const SYS_FS_UNLINK: u64 = 34;
pub const SYS_FS_RENAME: u64 = 35;
pub const SYS_FS_READDIR: u64 = 36;
pub const SYS_FS_SYNC: u64 = 37;

/// File metadata returned by `SYS_FS_STAT` (`M7` Storage ABI).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyscallFsStat {
    pub inode_num: u64,
    pub size_bytes: u64,
    pub free_blocks: u64,
    pub total_blocks: u64,
    pub is_dir: u32,
    pub perms: u32,
    pub owner_pid: u32,
    pub free_inodes: u32,
}

/// Compact directory entry returned by `SYS_FS_READDIR`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyscallDirEntry {
    pub name: [u8; 24],
    pub name_len: u8,
    pub is_dir: u8,
    pub perms: u16,
    pub size_bytes: u32,
}

// Memory protection flags (`SYS_MMAP`, `SYS_SHM_MAP`)
pub const PROT_NONE: u64 = 0;
pub const PROT_READ: u64 = 1 << 0;
pub const PROT_WRITE: u64 = 1 << 1;
pub const PROT_EXEC: u64 = 1 << 2;
pub const PROT_VALID_MASK: u64 = PROT_READ | PROT_WRITE | PROT_EXEC;

// IPC timeout / wait flags (`0` preserves backwards-compatible blocking default)
pub const IPC_FLAG_NONBLOCK: u64 = 1 << 63;
pub const SYS_WAIT_WNOHANG: u64 = 1;

static NEXT_IPC_SEQ: AtomicU64 = AtomicU64::new(1);

#[inline]
fn next_ipc_seq() -> u64 {
    NEXT_IPC_SEQ.fetch_add(1, Ordering::Relaxed)
}

/// Decodes timeout argument while keeping `0` as default blocking infinite wait
/// for backwards-compatible EL0 callers, `u64::MAX` / `IPC_FLAG_NONBLOCK` as non-blocking,
/// and positive bounded values `< (1 << 62)` as tick timeouts (`10 ms/tick` at 100 Hz).
#[inline]
fn decode_ipc_timeout(arg: u64) -> (bool, Option<u64>) {
    if arg == u64::MAX || (arg & IPC_FLAG_NONBLOCK) != 0 {
        (true, None)
    } else if arg == 0 {
        (false, None)
    } else {
        let ticks = arg.min(10_000_000);
        (false, Some(crate::interrupts::get_ticks().saturating_add(ticks)))
    }
}

/// Read-only wall-clock and monotonic timer snapshot returned by `SYS_TIME_GET` (`SP-119`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyscallTimeInfo {
    pub utc_epoch_sec: i64,
    pub monotonic_ms: u64,
    pub cntfrq_hz: u64,
    pub subsec_ms: u32,
    pub tz_offset_sec: i32,
    pub source_kind: u32,
    pub clock_24h: u8,
    pub wall_valid: u8,
    pub _pad: [u8; 2],
}

/// User-space scanout metadata returned by `SYS_FB_INFO` (`DEBT-01` / `DEF-001`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyscallFbInfo {
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bpp: u32,
    pub phys_base: u64,
    pub size_bytes: u64,
}

/// User-space input event sample returned by `SYS_TOUCH_POLL` (`DEBT-01` / `DEF-001`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyscallTouchEvent {
    pub event_type: u32,
    pub x_or_code: i32,
    pub y_or_value: i32,
    pub flags: u32,
}

static UX_INPUT_QUEUE: crate::sync::Spinlock<crate::driver_framework::InputDriver> =
    crate::sync::Spinlock::new_ranked(
        crate::driver_framework::InputDriver::new(1, 0),
        crate::sync::LockRank::InputQueue,
        true,
    );

/// Enqueues a raw input event into the bounded kernel ring buffer for `SYS_TOUCH_POLL`.
/// Under overflow, evicts the oldest intermediate motion (`MouseMove` with bit 0 set)
/// before dropping edge transitions (`MouseButton`, release `Up`/`Cancel`, key transitions).
pub fn push_ux_input_event(
    event_type: crate::driver_framework::InputEventType,
    code: u16,
    value: i32,
    buttons: u8,
) -> bool {
    let mut q = UX_INPUT_QUEUE.lock_irqsave();
    q.is_ready = true;
    let cap = crate::driver_framework::reference::input::MAX_INPUT_EVENTS;
    if q.count >= cap {
        let is_motion =
            event_type == crate::driver_framework::InputEventType::MouseMove && (buttons & 1) != 0;
        let same_slot = buttons & 0xF0;
        if is_motion {
            // Coalesce into newest queued motion for the same contact slot when saturated.
            for rev in 0..q.count {
                let idx = (q.head + cap - 1 - rev) % cap;
                let ev = &mut q.events[idx];
                if ev.event_type == crate::driver_framework::InputEventType::MouseMove
                    && (ev.buttons & 1) != 0
                    && (ev.buttons & 0xF0) == same_slot
                {
                    ev.code = code;
                    ev.value = value;
                    ev.buttons = buttons;
                    q.total_events += 1;
                    return true;
                }
            }
            return false;
        }
        // Evict oldest motion slot (or oldest slot) so Down/Up/Cancel edges are never lost.
        let mut evict_rel = 0usize;
        for off in 0..q.count {
            let idx = (q.tail + off) % cap;
            if q.events[idx].event_type == crate::driver_framework::InputEventType::MouseMove
                && (q.events[idx].buttons & 1) != 0
            {
                evict_rel = off;
                break;
            }
        }
        for off in evict_rel..(q.count - 1) {
            let dst = (q.tail + off) % cap;
            let src = (q.tail + off + 1) % cap;
            q.events[dst] = q.events[src];
        }
        q.head = (q.head + cap - 1) % cap;
        q.count -= 1;
    }
    let idx = q.head;
    q.events[idx] = crate::driver_framework::InputEvent {
        event_type,
        code,
        value,
        buttons,
    };
    q.head = (q.head + 1) % cap;
    q.count += 1;
    q.total_events += 1;
    true
}

#[cfg(test)]
pub fn clear_ux_input_queue_for_test() {
    let mut q = UX_INPUT_QUEUE.lock_irqsave();
    q.head = 0;
    q.tail = 0;
    q.count = 0;
    q.total_events = 0;
}

#[cfg(test)]
pub fn pop_ux_input_event_for_test() -> Option<crate::driver_framework::InputEvent> {
    UX_INPUT_QUEUE.lock_irqsave().pop_event()
}

// Error codes
pub const EPERM: i64 = -1;
pub const ENOENT: i64 = -2;
pub const EIO: i64 = -5;
pub const EBADF: i64 = -9;
pub const ENOMEM: i64 = -12;
pub const EACCES: i64 = -13;
pub const EFAULT: i64 = -14;
pub const EBUSY: i64 = -16;
pub const EEXIST: i64 = -17;
pub const ENODEV: i64 = -19;
pub const EISDIR: i64 = -21;
pub const EINVAL: i64 = -22;
pub const ENOSPC: i64 = -28;
pub const EROFS: i64 = -30;
pub const ENOSYS: i64 = -38;
pub const EADDRINUSE: i64 = -98;
pub const ETIMEDOUT: i64 = -110;
pub const ECONNREFUSED: i64 = -111;

fn map_fs_errno(msg: &str) -> i64 {
    if msg.starts_with("EPERM") {
        EPERM
    } else if msg.starts_with("ENOENT") {
        ENOENT
    } else if msg.starts_with("EBADF") {
        EBADF
    } else if msg.starts_with("EEXIST") {
        EEXIST
    } else if msg.starts_with("ENODEV") {
        ENODEV
    } else if msg.starts_with("EISDIR") {
        EISDIR
    } else if msg.starts_with("EINVAL") {
        EINVAL
    } else if msg.starts_with("ENOSPC") {
        ENOSPC
    } else if msg.starts_with("EROFS") {
        EROFS
    } else if msg.starts_with("ETIMEDOUT") {
        ETIMEDOUT
    } else {
        EIO
    }
}

fn copy_user_filename(ptr: usize, len: usize) -> Result<alloc::string::String, i64> {
    if len == 0 || len > 24 {
        return Err(EINVAL);
    }
    let mut buf = [0u8; 24];
    copy_from_user(ptr, &mut buf[..len])?;
    let s = core::str::from_utf8(&buf[..len]).map_err(|_| EINVAL)?;
    if s.is_empty() || s.contains('/') || s.contains("..") {
        return Err(EINVAL);
    }
    Ok(alloc::string::String::from(s))
}

fn current_proc_sandbox_flag(pid: u32) -> bool {
    let sched = SCHEDULER.lock_irqsave();
    if let Some(p) = sched.current_process() {
        p.pid == pid && p.is_sandboxed
    } else {
        false
    }
}

fn lookup_file_cap(pid: u32, cap_handle: CapHandle, need_write: bool) -> Result<usize, i64> {
    let sched = SCHEDULER.lock_irqsave();
    let Some(proc) = sched.current_process() else {
        return Err(EPERM);
    };
    if proc.pid != pid {
        return Err(EPERM);
    }
    let Ok(cap) = proc.cap_table.get(cap_handle) else {
        return Err(EBADF);
    };
    if !matches!(cap.cap_type, CapType::File(_)) {
        return Err(EBADF);
    }
    let need = if need_write { CapRights::WRITE } else { CapRights::READ };
    if !cap.rights.contains(need) {
        return Err(EPERM);
    }
    Ok(cap.badge as usize)
}

/// Validates that a user-provided memory buffer falls strictly within user virtual memory
/// and strictly outside the NULL pointer trap zone (INV-MEM-001).
pub fn validate_user_buffer(ptr: usize, len: usize) -> Result<(), i64> {
    if len == 0 {
        return Ok(());
    }
    if !is_valid_user_address(ptr) {
        return Err(EFAULT);
    }
    let end = ptr.checked_add(len).ok_or(EFAULT)?;
    if end > USER_SPACE_END {
        return Err(EFAULT);
    }
    Ok(())
}

/// Safely copies `dst.len()` bytes out of the active user process's `AddressSpace` via `PHYS_DIRECT_MAP`.
pub fn copy_from_user(user_va: usize, dst: &mut [u8]) -> Result<(), i64> {
    if dst.is_empty() {
        return Ok(());
    }
    validate_user_buffer(user_va, dst.len())?;
    {
        let sched = SCHEDULER.lock_irqsave();
        if let Some(proc) = sched.current_process() {
            return proc.address_space.copy_from_user(user_va, dst);
        }
    }
    let cur = CURRENT_PROCESS.lock_irqsave();
    if let Some(proc) = cur.as_ref() {
        proc.address_space.copy_from_user(user_va, dst)
    } else {
        Err(EPERM)
    }
}

/// Safely copies `src` bytes into writable user pages of the active process via `PHYS_DIRECT_MAP`.
pub fn copy_to_user(user_va: usize, src: &[u8]) -> Result<(), i64> {
    if src.is_empty() {
        return Ok(());
    }
    validate_user_buffer(user_va, src.len())?;
    {
        let mut sched = SCHEDULER.lock_irqsave();
        if let Some(proc) = sched.current_process_mut() {
            return proc.address_space.copy_to_user(user_va, src);
        }
    }
    let mut cur = CURRENT_PROCESS.lock_irqsave();
    if let Some(proc) = cur.as_mut() {
        proc.address_space.copy_to_user(user_va, src)
    } else {
        Err(EPERM)
    }
}

fn check_mapped_user_range_with_perm(out_ptr: usize, size: usize, require_write: bool) -> i64 {
    if let Err(err) = validate_user_buffer(out_ptr, size) {
        return err;
    }
    if size == 0 {
        return 0;
    }
    let check_fn = |space: &mut AddressSpace| -> i64 {
        let start_page = out_ptr & !(PAGE_SIZE_4K - 1);
        let end_page = (out_ptr + size - 1) & !(PAGE_SIZE_4K - 1);
        let mut page = start_page;
        while page <= end_page {
            match space.translate(page) {
                Some((_, flags)) if flags.is_user() => {
                    if require_write {
                        if flags.is_cow() {
                            if space.resolve_cow_if_needed(page).is_err() {
                                return EFAULT;
                            }
                        } else if !flags.is_writable() {
                            return EFAULT;
                        }
                    }
                }
                _ => return EFAULT,
            }
            page = page.saturating_add(PAGE_SIZE_4K);
        }
        0
    };
    {
        let mut sched = SCHEDULER.lock_irqsave();
        if let Some(proc) = sched.current_process_mut() {
            return check_fn(&mut proc.address_space);
        }
    }
    let mut cur = CURRENT_PROCESS.lock_irqsave();
    if let Some(proc) = cur.as_mut() {
        check_fn(&mut proc.address_space)
    } else {
        EPERM
    }
}

fn check_mapped_user_range(out_ptr: usize, size: usize) -> i64 {
    check_mapped_user_range_with_perm(out_ptr, size, true)
}

#[inline]
fn struct_as_bytes<T: Copy>(val: &T) -> &[u8] {
    // SAFETY: `val` is a `#[repr(C)]` Copy struct whose size bytes are readable for serialization.
    unsafe { core::slice::from_raw_parts(val as *const T as *const u8, core::mem::size_of::<T>()) }
}

fn pack_ipc_msg_bytes(msg: &IpcMessage) -> [u8; 40] {
    let mut buf = [0u8; 40];
    buf[0..8].copy_from_slice(&msg.label.to_le_bytes());
    buf[8..16].copy_from_slice(&msg.data[0].to_le_bytes());
    buf[16..24].copy_from_slice(&msg.data[1].to_le_bytes());
    buf[24..32].copy_from_slice(&msg.data[2].to_le_bytes());
    buf[32..40].copy_from_slice(&msg.data[3].to_le_bytes());
    buf
}

fn verify_device_read_cap(cap_handle: u32, expected_dev_id: u32) -> i64 {
    let sched = SCHEDULER.lock_irqsave();
    let Some(proc) = sched.current_process() else {
        return EPERM;
    };
    let (pid, is_sandboxed) = (proc.pid, proc.is_sandboxed);
    match proc.cap_table.get(cap_handle) {
        Ok(cap) => {
            if !cap.rights.contains(CapRights::READ) {
                return EPERM;
            }
            match cap.cap_type {
                CapType::Device(dev_id) if dev_id == expected_dev_id => {
                    enforce_policy(
                        pid,
                        is_sandboxed,
                        Resource::Any,
                        CapRights::READ,
                        None,
                    )
                }
                _ => EPERM,
            }
        }
        Err(err) => err,
    }
}

/// Evaluates `POLICY_ENGINE` (and `CONSENT_BROKER` if needed), respecting lock order:
/// `ConsentBroker(10) -> PolicyEngine(11) -> AuditLog(12)`.
fn enforce_policy(
    pid: ProcessId,
    is_sandboxed: bool,
    resource: Resource,
    rights: CapRights,
    audit_allow_event: Option<(AuditEventType, u32)>,
) -> i64 {
    let now_ticks = crate::interrupts::get_ticks();
    let has_consent = {
        let broker = CONSENT_BROKER.lock_irqsave();
        match resource {
            Resource::Endpoint(id) => broker.check_consent(pid, id, rights, now_ticks),
            _ => broker.check_consent(pid, 0, rights, now_ticks),
        }
    };

    let decision = POLICY_ENGINE
        .lock_irqsave()
        .evaluate(&Subject::Process(pid), &resource, rights);

    match decision {
        PolicyDecision::Allowed { rule_id, .. } => {
            if let Some((ev, tid)) = audit_allow_event {
                AUDIT_LOG
                    .lock_irqsave()
                    .record_rotating(ev, pid, tid.max(rule_id), rights, now_ticks);
            }
            0
        }
        PolicyDecision::Denied { rule_id, .. } => {
            if rule_id.is_some() || is_sandboxed {
                AUDIT_LOG.lock_irqsave().record_rotating(
                    AuditEventType::PolicyDeny,
                    pid,
                    rule_id.unwrap_or(0),
                    rights,
                    now_ticks,
                );
                EPERM
            } else {
                if let Some((ev, tid)) = audit_allow_event {
                    AUDIT_LOG
                        .lock_irqsave()
                        .record_rotating(ev, pid, tid, rights, now_ticks);
                }
                0
            }
        }
        PolicyDecision::NeedsConsent { rule_id, .. } => {
            if has_consent {
                if let Some((ev, tid)) = audit_allow_event {
                    AUDIT_LOG
                        .lock_irqsave()
                        .record_rotating(ev, pid, tid.max(rule_id), rights, now_ticks);
                }
                0
            } else {
                AUDIT_LOG.lock_irqsave().record_rotating(
                    AuditEventType::PolicyConsentRequired,
                    pid,
                    rule_id,
                    rights,
                    now_ticks,
                );
                EPERM
            }
        }
    }
}

fn retain_cap_object_refs(cap: &Capability) -> Result<(), i64> {
    match cap.cap_type {
        CapType::Shm(shm_id) => SHM_REGISTRY.lock_irqsave().retain_cap(shm_id),
        CapType::Object(kobj_id) => OBJECT_TABLE.lock_irqsave().retain(kobj_id),
        _ => Ok(()),
    }
}

fn release_cap_object_refs(cap: &Capability) {
    match cap.cap_type {
        CapType::Shm(shm_id) => {
            let _ = SHM_REGISTRY.lock_irqsave().release_cap(shm_id);
        }
        CapType::Object(kobj_id) => {
            let _ = OBJECT_TABLE.lock_irqsave().release(kobj_id);
        }
        _ => {}
    }
}

fn deliver_ipc_to_receiver(
    recv_proc: &mut crate::task::Process,
    msg: &IpcMessage,
    transferred_cap: Option<Capability>,
    call_reply_auth: Option<ReplyAuthority>,
    mirror_ns: bool,
) {
    let recv_out_buf = recv_proc.context.x[1] as usize;
    let recv_cap_h = if let Some(cap) = transferred_cap {
        match recv_proc.cap_table.insert(cap) {
            Ok(h) => {
                if mirror_ns {
                    if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(recv_proc.pid) {
                        let _ = ns.table.insert_at(cap_handle_index(h), cap);
                    }
                }
                h as u64
            }
            Err(_) => {
                release_cap_object_refs(&cap);
                0
            }
        }
    } else {
        0
    };

    if let Some(auth) = call_reply_auth {
        recv_proc.reply_target = Some(auth);
    }

    recv_proc.context.x[1] = recv_cap_h;
    if recv_out_buf != 0 {
        let packed = pack_ipc_msg_bytes(msg);
        recv_proc.context.x[0] = match recv_proc.address_space.copy_to_user(recv_out_buf, &packed) {
            Ok(()) => 0,
            Err(e) => e as u64,
        };
    } else {
        recv_proc.context.x[2] = msg.label;
        recv_proc.context.x[3] = msg.data[0];
        recv_proc.context.x[4] = msg.data[1];
        recv_proc.context.x[0] = 0;
    }
}

fn finish_block_outcome(outcome: BlockScheduleOutcome, context: &mut UserContext, exit_code: i32) {
    match outcome {
        BlockScheduleOutcome::Switched => {}
        BlockScheduleOutcome::WaitIdle => wait_in_idle_and_dispatch(context),
        BlockScheduleOutcome::NoProcessesLeft => terminate_current_process(exit_code),
    }
}

/// Dispatches system calls issued from EL0 via SVC #0
pub fn handle_syscall(context: &mut UserContext) {
    let syscall_num = context.x[8];

    let (has_perm, has_sched_proc, pid) = {
        let sched = SCHEDULER.lock_irqsave();
        if let Some(proc) = sched.current_process() {
            let allowed = if syscall_num < 64 {
                (proc.syscall_mask & (1 << syscall_num)) != 0
            } else {
                false
            };
            (allowed, true, proc.pid)
        } else {
            (true, false, 0)
        }
    };

    if !has_perm {
        log_warn!(
            "syscall",
            "Process {} denied syscall {} by permission bitmap (EPERM)",
            pid,
            syscall_num
        );
        context.x[0] = EPERM as u64;
        return;
    }

    if syscall_num == SYS_GETCPU {
        let cpu = crate::arch::aarch64::percpu::current_cpu_id() as u64;
        let mpidr = crate::smp::hw_cpu_mpidr(cpu as u8);
        context.x[0] = cpu;
        context.x[1] = mpidr;
        return;
    }

    if syscall_num == SYS_GETPID {
        context.x[0] = if has_sched_proc {
            pid as u64
        } else {
            CURRENT_PROCESS
                .lock_irqsave()
                .as_ref()
                .map(|p| p.pid)
                .unwrap_or(0) as u64
        };
        return;
    }

    handle_syscall_slow(context, syscall_num, has_sched_proc, pid);
}

#[inline(never)]
fn handle_syscall_slow(context: &mut UserContext, syscall_num: u64, has_sched_proc: bool, pid: u32) {
    let arg0 = context.x[0];
    let arg1 = context.x[1];
    let arg2 = context.x[2];
    let arg3 = context.x[3];
    let arg4 = context.x[4];
    let arg5 = context.x[5];

    let ret: i64 = match syscall_num {
        SYS_YIELD => {
            context.x[0] = 0;
            let _ = SCHEDULER.lock_irqsave().yield_current(context);
            return;
        }

        SYS_WRITE => {
            let fd = arg0 as usize;
            let buf_ptr = arg1 as usize;
            let count = arg2 as usize;

            if fd != 1 && fd != 2 {
                EBADF
            } else if count > 4096 {
                EINVAL
            } else if count == 0 {
                0
            } else {
                let (has_write_cap, proc_pid, is_sandboxed) = {
                    let sched = SCHEDULER.lock_irqsave();
                    if let Some(proc) = sched.current_process() {
                        let cap_ok = if proc.is_sandboxed {
                            proc.cap_table.has_capability(|c| {
                                matches!(c.cap_type, CapType::Device(0))
                                    && c.rights.contains(CapRights::WRITE)
                            })
                        } else {
                            true
                        };
                        (cap_ok, proc.pid, proc.is_sandboxed)
                    } else {
                        (true, pid, false)
                    }
                };
                if !has_write_cap {
                    return context.x[0] = EPERM as u64;
                }
                let pol_rc = enforce_policy(
                    proc_pid,
                    is_sandboxed,
                    Resource::Syscall(SYS_WRITE as u32),
                    CapRights::WRITE,
                    None,
                );
                if pol_rc != 0 {
                    return context.x[0] = pol_rc as u64;
                }

                // Read safely through `copy_from_user` into stack buffer (never raw user ptr deref)
                let mut kbuf = [0u8; 256];
                let mut off = 0usize;
                let mut err_rc = 0i64;
                while off < count {
                    let chunk = core::cmp::min(kbuf.len(), count - off);
                    if let Err(e) = copy_from_user(buf_ptr + off, &mut kbuf[..chunk]) {
                        err_rc = e;
                        break;
                    }
                    off += chunk;
                }
                if err_rc != 0 {
                    err_rc
                } else {
                    let mut printed = 0usize;
                    while printed < count {
                        let chunk = core::cmp::min(kbuf.len(), count - printed);
                        if copy_from_user(buf_ptr + printed, &mut kbuf[..chunk]).is_ok() {
                            for &b in &kbuf[..chunk] {
                                print!("{}", b as char);
                            }
                        }
                        printed += chunk;
                    }
                    count as i64
                }
            }
        }

        SYS_EXIT => {
            let status = arg0 as i32;
            log_info!("proc", "User process issued sys_exit(status: {})", status);
            let outcome = SCHEDULER.lock_irqsave().exit_current(status, context);
            finish_block_outcome(outcome, context, status);
            return;
        }

        SYS_GETPID => {
            if has_sched_proc {
                pid as i64
            } else {
                CURRENT_PROCESS
                    .lock_irqsave()
                    .as_ref()
                    .map(|p| p.pid)
                    .unwrap_or(0) as i64
            }
        }

        SYS_SCHED_HINT => {
            let hint_val = arg0 as u32;
            if let Some(hint) = SchedHint::from_u32(hint_val) {
                let mut sched = SCHEDULER.lock_irqsave();
                let cur_pid = sched.current_process().map(|p| p.pid).unwrap_or(0);
                sched.sched_hint(cur_pid, hint);
                0
            } else {
                EINVAL
            }
        }

        SYS_CAP_MINT => {
            let src_handle = arg0 as u32;
            let new_rights = CapRights::from_bits(arg1 as u32);
            let badge = arg2;

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let pol = enforce_policy(
                caller_pid,
                is_sandboxed,
                Resource::Syscall(SYS_CAP_MINT as u32),
                CapRights::GRANT,
                Some((AuditEventType::CapabilityGrant, src_handle)),
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            match proc.cap_table.mint(src_handle, new_rights, badge) {
                Ok(new_handle) => {
                    if let Ok(slot) = proc.cap_table.get_mut(new_handle) {
                        slot.parent_pid = Some(caller_pid);
                        slot.parent_handle = Some(src_handle);
                        let cap_copy = *slot;
                        if let Err(err) = retain_cap_object_refs(&cap_copy) {
                            let _ = proc.cap_table.drop_slot(new_handle);
                            return context.x[0] = err as u64;
                        }
                        if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(caller_pid) {
                            let _ = ns.table.insert_at(cap_handle_index(new_handle), cap_copy);
                        }
                    }
                    new_handle as i64
                }
                Err(err) => err,
            }
        }

        SYS_CAP_REVOKE => {
            let root_handle = arg0 as u32;
            let mut sched = SCHEDULER.lock_irqsave();
            let Some((caller_pid, is_sandboxed, valid_root)) = sched.current_process().map(|p| {
                let ok = p.cap_table.get(root_handle).is_ok();
                (p.pid, p.is_sandboxed, ok)
            }) else {
                return context.x[0] = EPERM as u64;
            };
            if !valid_root {
                return context.x[0] = EBADF as u64;
            }
            let pol = enforce_policy(
                caller_pid,
                is_sandboxed,
                Resource::Syscall(SYS_CAP_REVOKE as u32),
                CapRights::GRANT,
                Some((AuditEventType::CapabilityRevoke, root_handle)),
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            // Collect transitive CDT closure across all live processes (anti-ABA generation checked)
            let mut worklist: Vec<(ProcessId, CapHandle, bool)> = vec![(caller_pid, root_handle, true)];
            let mut revoked_slots: Vec<(ProcessId, CapHandle, CapType, bool)> = Vec::new();
            let mut cursor = 0usize;

            while cursor < worklist.len() {
                let (cur_pid, cur_handle, is_root) = worklist[cursor];
                cursor += 1;

                let mut newly_found: Vec<(ProcessId, CapHandle, CapType, bool)> = Vec::new();
                sched.visit_all_processes_mut(|p| {
                    for idx in 0..MAX_CAPABILITIES {
                        let slot = p.cap_table.slots[idx];
                        if !slot.is_valid {
                            continue;
                        }
                        let gen = p.cap_table.generations[idx];
                        let h = make_cap_handle(idx, gen);
                        let is_self = p.pid == cur_pid && h == cur_handle;
                        let is_local_child = p.pid == cur_pid
                            && slot.parent_slot == Some(cap_handle_index(cur_handle) as u32)
                            && (slot.parent_handle.is_none() || slot.parent_handle == Some(cur_handle));
                        let is_cross_child = slot.parent_pid == Some(cur_pid)
                            && slot.parent_handle == Some(cur_handle);

                        if is_self || is_local_child || is_cross_child {
                            if !worklist.iter().any(|(wp, wh, _)| *wp == p.pid && *wh == h)
                                && !newly_found.iter().any(|(np, nh, _, _)| *np == p.pid && *nh == h)
                            {
                                newly_found.push((p.pid, h, slot.cap_type, is_self && is_root));
                            }
                        }
                    }
                });

                // Apply root target if first step
                if is_root {
                    if let Some(root_p) = sched.find_process_mut(cur_pid) {
                        if let Ok(cap) = root_p.cap_table.get(cur_handle) {
                            let cap_type = cap.cap_type;
                            if !revoked_slots.iter().any(|(rp, rh, _, _)| *rp == cur_pid && *rh == cur_handle) {
                                revoked_slots.push((cur_pid, cur_handle, cap_type, true));
                            }
                        }
                    }
                }
                for (np, nh, cap_type, root_flag) in newly_found {
                    if !worklist.iter().any(|(wp, wh, _)| *wp == np && *wh == nh) {
                        worklist.push((np, nh, false));
                    }
                    if !revoked_slots.iter().any(|(rp, rh, _, _)| *rp == np && *rh == nh) {
                        revoked_slots.push((np, nh, cap_type, root_flag));
                    }
                }
            }

            let mut total_revoked = 0usize;
            for (target_pid, target_h, cap_type, _root_flag) in &revoked_slots {
                let slot_idx = cap_handle_index(*target_h);
                if let Some(target_p) = sched.find_process_mut(*target_pid) {
                    if let Ok(dropped) = target_p.cap_table.drop_slot(*target_h) {
                        total_revoked += 1;
                        let is_origin_root =
                            dropped.parent_handle.is_none() && dropped.parent_slot.is_none();
                        if let CapType::Shm(shm_id) = dropped.cap_type {
                            let unmaps = SHM_REGISTRY.lock_irqsave().drain_revoked_mappings(
                                shm_id,
                                *target_pid,
                                slot_idx,
                                is_origin_root,
                            );
                            for (map_pid, va, pages) in unmaps {
                                if let Some(mp) = sched.find_process_mut(map_pid) {
                                    let _ = mp.address_space.unmap_user_shared_exact(va, pages.len());
                                }
                                SHM_REGISTRY
                                    .lock_irqsave()
                                    .finish_unmap_and_maybe_destroy(shm_id, &pages);
                            }
                            let _ = SHM_REGISTRY.lock_irqsave().release_cap(shm_id);
                        } else if let CapType::Object(kobj_id) = dropped.cap_type {
                            let _ = OBJECT_TABLE.lock_irqsave().release(kobj_id);
                        } else if is_origin_root {
                            if let CapType::Endpoint(ep_id) = cap_type {
                                let drained = ENDPOINT_REGISTRY.lock_irqsave().destroy_endpoint_drain(*ep_id);
                                if let Ok(closed) = drained {
                                    for s in closed.senders {
                                        if let Some(c) = s.transferred_cap {
                                            release_cap_object_refs(&c);
                                        }
                                        sched.wake_process(s.sender_pid, |sp| {
                                            sp.context.x[0] = ECONNREFUSED as u64;
                                        });
                                    }
                                    for r in closed.receivers {
                                        sched.wake_process(r.receiver_pid, |rp| {
                                            rp.context.x[0] = ECONNREFUSED as u64;
                                        });
                                    }
                                }
                            } else if let CapType::Notification(notif_id) = cap_type {
                                if let Ok(waiters) = NOTIFICATION_REGISTRY
                                    .lock_irqsave()
                                    .destroy_notification_drain(*notif_id)
                                {
                                    for w in waiters {
                                        sched.wake_process(w.receiver_pid, |wp| {
                                            wp.context.x[0] = EBADF as u64;
                                        });
                                    }
                                }
                            }
                        }
                        if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(*target_pid) {
                            let _ = ns.table.drop_slot(*target_h);
                        }
                    }
                }
            }
            total_revoked as i64
        }

        SYS_CAP_DROP => {
            let handle = arg0 as u32;
            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            match proc.cap_table.drop_slot(handle) {
                Ok(cap) => {
                    release_cap_object_refs(&cap);
                    if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(caller_pid) {
                        let _ = ns.table.drop_slot(handle);
                    }
                    AUDIT_LOG.lock_irqsave().record_rotating(
                        AuditEventType::CapabilityRevoke,
                        caller_pid,
                        handle,
                        cap.rights,
                        crate::interrupts::get_ticks(),
                    );
                    0
                }
                Err(err) => err,
            }
        }

        SYS_ENDPOINT_CREATE => {
            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let pol = enforce_policy(
                caller_pid,
                is_sandboxed,
                Resource::Syscall(SYS_ENDPOINT_CREATE as u32),
                CapRights::ALL,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }
            let ep_create_res = ENDPOINT_REGISTRY.lock_irqsave().create_endpoint();
            match ep_create_res {
                Ok(ep_id) => {
                    let cap = Capability::new(CapType::Endpoint(ep_id), CapRights::ALL, caller_pid as u64);
                    match proc.cap_table.insert(cap) {
                        Ok(h) => {
                            if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(caller_pid) {
                                let _ = ns.table.insert_at(cap_handle_index(h), cap);
                            }
                            h as i64
                        }
                        Err(e) => {
                            let _ = ENDPOINT_REGISTRY.lock_irqsave().destroy_endpoint(ep_id);
                            e
                        }
                    }
                }
                Err(e) => e,
            }
        }

        SYS_IPC_SEND => {
            let ep_handle = arg0 as u32;
            let label = arg1;
            let data = [arg2, arg3, 0, 0];
            let transfer_handle = if arg4 != 0 && arg4 != 0xFFFF_FFFF && arg4 != u64::MAX {
                Some(arg4 as u32)
            } else {
                None
            };
            let (nonblocking, deadline_tick) = decode_ipc_timeout(arg5);

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process() else {
                return context.x[0] = EPERM as u64;
            };
            let sender_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let ep_id = match proc.cap_table.get(ep_handle) {
                Ok(cap) => {
                    if !cap.rights.contains(CapRights::WRITE) && !cap.rights.contains(CapRights::CALL) {
                        return context.x[0] = EPERM as u64;
                    }
                    match cap.cap_type {
                        CapType::Endpoint(id) => id,
                        _ => return context.x[0] = EINVAL as u64,
                    }
                }
                Err(err) => return context.x[0] = err as u64,
            };

            let pol = enforce_policy(
                sender_pid,
                is_sandboxed,
                Resource::Endpoint(ep_id),
                CapRights::WRITE,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            let transferred_cap = if let Some(th) = transfer_handle {
                match proc.cap_table.get(th) {
                    Ok(c) => {
                        if !c.rights.contains(CapRights::GRANT) {
                            return context.x[0] = EPERM as u64;
                        }
                        let mut cloned = *c;
                        cloned.parent_pid = Some(sender_pid);
                        cloned.parent_handle = Some(th);
                        cloned.parent_slot = None;
                        if let Err(err) = retain_cap_object_refs(&cloned) {
                            return context.x[0] = err as u64;
                        }
                        Some(cloned)
                    }
                    Err(err) => return context.x[0] = err as u64,
                }
            } else {
                None
            };

            let ipc_seq = next_ipc_seq();
            let msg = IpcMessage::new(label, data, transfer_handle);
            let send_res = ENDPOINT_REGISTRY.lock_irqsave().send_ex(
                sender_pid,
                ep_id,
                msg,
                transferred_cap,
                ipc_seq,
                false,
                nonblocking,
            );
            match send_res {
                Ok(IpcSendResult::RendezvousDelivered { receiver_pid }) => {
                    sched.wake_process(receiver_pid, |recv_proc| {
                        deliver_ipc_to_receiver(recv_proc, &msg, transferred_cap, None, true);
                    });
                    0
                }
                Ok(IpcSendResult::SenderQueued) => {
                    if let Some(p) = sched.current_process_mut() {
                        p.ipc_seq = ipc_seq;
                        p.ipc_block_state = IpcBlockState::EndpointSend { ep_id, seq: ipc_seq };
                        p.ipc_deadline_tick = deadline_tick;
                    }
                    context.x[0] = 0;
                    let outcome = sched.block_current_and_schedule(context);
                    drop(sched);
                    finish_block_outcome(outcome, context, -11);
                    return;
                }
                Err(err) => {
                    if let Some(c) = transferred_cap {
                        release_cap_object_refs(&c);
                    }
                    err
                }
            }
        }

        SYS_IPC_RECV => {
            let ep_handle = arg0 as u32;
            let out_buf = arg1 as usize;
            let (nonblocking, deadline_tick) = decode_ipc_timeout(arg2);

            if out_buf != 0 {
                let map_rc = check_mapped_user_range(out_buf, 40);
                if map_rc != 0 {
                    return context.x[0] = map_rc as u64;
                }
            }

            let mut sched = SCHEDULER.lock_irqsave();
            // Fail any orphaned un-replied CALL client cleanly if server overwrites its reply slot
            let orphaned_reply = sched
                .current_process_mut()
                .and_then(|p| p.reply_target.take());
            if let Some(auth) = orphaned_reply {
                sched.wake_process(auth.client_pid, |cp| {
                    if matches!(cp.ipc_block_state, IpcBlockState::WaitingForReply { seq, .. } if seq == auth.expected_seq) {
                        cp.context.x[0] = ECONNREFUSED as u64;
                        cp.context.x[1] = 0;
                    }
                });
            }

            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let receiver_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let ep_id = match proc.cap_table.get(ep_handle) {
                Ok(cap) => {
                    if !cap.rights.contains(CapRights::READ) && !cap.rights.contains(CapRights::CALL) {
                        return context.x[0] = EPERM as u64;
                    }
                    match cap.cap_type {
                        CapType::Endpoint(id) => id,
                        _ => return context.x[0] = EINVAL as u64,
                    }
                }
                Err(err) => return context.x[0] = err as u64,
            };

            let pol = enforce_policy(
                receiver_pid,
                is_sandboxed,
                Resource::Endpoint(ep_id),
                CapRights::READ,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            let ipc_seq = next_ipc_seq();
            let recv_res = ENDPOINT_REGISTRY
                .lock_irqsave()
                .recv_ex(receiver_pid, ep_id, ipc_seq, nonblocking);
            match recv_res {
                Ok(IpcRecvExResult::RendezvousReceived {
                    sender_pid,
                    msg,
                    transferred_cap,
                    call_seq,
                }) => {
                    let recv_cap_h = if let Some(cap) = transferred_cap {
                        match proc.cap_table.insert(cap) {
                            Ok(h) => {
                                if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(receiver_pid) {
                                    let _ = ns.table.insert_at(cap_handle_index(h), cap);
                                }
                                h as u64
                            }
                            Err(_) => {
                                release_cap_object_refs(&cap);
                                0
                            }
                        }
                    } else {
                        0
                    };
                    if let Some(cseq) = call_seq {
                        proc.reply_target = Some(ReplyAuthority {
                            client_pid: sender_pid,
                            expected_seq: cseq,
                            ep_id,
                        });
                    }
                    let w_res = if out_buf != 0 {
                        let packed = pack_ipc_msg_bytes(&msg);
                        proc.address_space.copy_to_user(out_buf, &packed)
                    } else {
                        context.x[2] = msg.label;
                        context.x[3] = msg.data[0];
                        context.x[4] = msg.data[1];
                        Ok(())
                    };
                    context.x[1] = recv_cap_h;

                    if let Some(cseq) = call_seq {
                        // Transition caller into WaitingForReply state (remains blocked until SYS_IPC_REPLY)
                        if let Some(sp) = sched.find_process_mut(sender_pid) {
                            let out_reply = match sp.ipc_block_state {
                                IpcBlockState::EndpointCall { out_buf, .. } => out_buf,
                                _ => 0,
                            };
                            sp.ipc_block_state = IpcBlockState::WaitingForReply {
                                seq: cseq,
                                out_buf: out_reply,
                            };
                        }
                    } else {
                        sched.wake_process(sender_pid, |sender_proc| {
                            sender_proc.context.x[0] = 0;
                        });
                    }
                    match w_res {
                        Ok(()) => 0,
                        Err(err) => err,
                    }
                }
                Ok(IpcRecvExResult::ReceiverQueued) => {
                    context.x[1] = out_buf as u64;
                    proc.ipc_seq = ipc_seq;
                    proc.ipc_block_state = IpcBlockState::EndpointRecv {
                        ep_id,
                        seq: ipc_seq,
                        out_buf,
                    };
                    proc.ipc_deadline_tick = deadline_tick;
                    let outcome = sched.block_current_and_schedule(context);
                    drop(sched);
                    finish_block_outcome(outcome, context, -11);
                    return;
                }
                Err(err) => err,
            }
        }

        SYS_IPC_CALL => {
            // ABI: x0=ep_handle, x1=out_reply_ptr (or 0), x2=label, x3=d0, x4=xfer_cap, x5=timeout_arg
            let ep_handle = arg0 as u32;
            let out_reply_ptr = arg1 as usize;
            let label = arg2;
            let d0 = arg3;
            let transfer_handle = if arg4 != 0 && arg4 != 0xFFFF_FFFF && arg4 != u64::MAX {
                Some(arg4 as u32)
            } else {
                None
            };
            let (nonblocking, deadline_tick) = decode_ipc_timeout(arg5);

            if out_reply_ptr != 0 {
                let map_rc = check_mapped_user_range(out_reply_ptr, 40);
                if map_rc != 0 {
                    return context.x[0] = map_rc as u64;
                }
            }

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process() else {
                return context.x[0] = EPERM as u64;
            };
            let client_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let ep_id = match proc.cap_table.get(ep_handle) {
                Ok(cap) => {
                    if !cap.rights.contains(CapRights::CALL) && !cap.rights.contains(CapRights::WRITE) {
                        return context.x[0] = EPERM as u64;
                    }
                    match cap.cap_type {
                        CapType::Endpoint(id) => id,
                        _ => return context.x[0] = EINVAL as u64,
                    }
                }
                Err(err) => return context.x[0] = err as u64,
            };

            let pol = enforce_policy(
                client_pid,
                is_sandboxed,
                Resource::Endpoint(ep_id),
                CapRights::CALL,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            let transferred_cap = if let Some(th) = transfer_handle {
                match proc.cap_table.get(th) {
                    Ok(c) => {
                        if !c.rights.contains(CapRights::GRANT) {
                            return context.x[0] = EPERM as u64;
                        }
                        let mut cloned = *c;
                        cloned.parent_pid = Some(client_pid);
                        cloned.parent_handle = Some(th);
                        cloned.parent_slot = None;
                        if let Err(err) = retain_cap_object_refs(&cloned) {
                            return context.x[0] = err as u64;
                        }
                        Some(cloned)
                    }
                    Err(err) => return context.x[0] = err as u64,
                }
            } else {
                None
            };

            let ipc_seq = next_ipc_seq();
            let msg = IpcMessage::new(label, [d0, 0, 0, 0], transfer_handle);
            let send_res = ENDPOINT_REGISTRY.lock_irqsave().send_ex(
                client_pid,
                ep_id,
                msg,
                transferred_cap,
                ipc_seq,
                true,
                nonblocking,
            );
            match send_res {
                Ok(IpcSendResult::RendezvousDelivered { receiver_pid }) => {
                    let auth = ReplyAuthority {
                        client_pid,
                        expected_seq: ipc_seq,
                        ep_id,
                    };
                    sched.wake_process(receiver_pid, |recv_proc| {
                        deliver_ipc_to_receiver(
                            recv_proc,
                            &msg,
                            transferred_cap,
                            Some(auth),
                            true,
                        );
                    });
                    if let Some(p) = sched.current_process_mut() {
                        p.ipc_seq = ipc_seq;
                        p.ipc_block_state = IpcBlockState::WaitingForReply {
                            seq: ipc_seq,
                            out_buf: out_reply_ptr,
                        };
                        p.ipc_deadline_tick = deadline_tick;
                    }
                    let outcome = sched.block_current_and_schedule(context);
                    drop(sched);
                    finish_block_outcome(outcome, context, -11);
                    return;
                }
                Ok(IpcSendResult::SenderQueued) => {
                    if let Some(p) = sched.current_process_mut() {
                        p.ipc_seq = ipc_seq;
                        p.ipc_block_state = IpcBlockState::EndpointCall {
                            ep_id,
                            seq: ipc_seq,
                            out_buf: out_reply_ptr,
                        };
                        p.ipc_deadline_tick = deadline_tick;
                    }
                    let outcome = sched.block_current_and_schedule(context);
                    drop(sched);
                    finish_block_outcome(outcome, context, -11);
                    return;
                }
                Err(err) => {
                    if let Some(c) = transferred_cap {
                        release_cap_object_refs(&c);
                    }
                    err
                }
            }
        }

        SYS_IPC_REPLY => {
            // ABI: x0=reply_label, x1=d0, x2=d1, x3=d2, x4=xfer_cap
            let reply_label = arg0;
            let data = [arg1, arg2, arg3, 0];
            let transfer_handle = if arg4 != 0 && arg4 != 0xFFFF_FFFF && arg4 != u64::MAX {
                Some(arg4 as u32)
            } else {
                None
            };

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(server) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let server_pid = server.pid;
            let Some(auth) = server.reply_target.take() else {
                return context.x[0] = EBADF as u64;
            };

            let transferred_cap = if let Some(th) = transfer_handle {
                match server.cap_table.get(th) {
                    Ok(c) => {
                        if !c.rights.contains(CapRights::GRANT) {
                            return context.x[0] = EPERM as u64;
                        }
                        let mut cloned = *c;
                        cloned.parent_pid = Some(server_pid);
                        cloned.parent_handle = Some(th);
                        cloned.parent_slot = None;
                        if let Err(err) = retain_cap_object_refs(&cloned) {
                            return context.x[0] = err as u64;
                        }
                        Some(cloned)
                    }
                    Err(err) => return context.x[0] = err as u64,
                }
            } else {
                None
            };

            let valid_client = sched
                .find_process_mut(auth.client_pid)
                .map(|cp| {
                    matches!(
                        cp.ipc_block_state,
                        IpcBlockState::WaitingForReply { seq, .. } if seq == auth.expected_seq
                    )
                })
                .unwrap_or(false);

            if !valid_client {
                if let Some(c) = transferred_cap {
                    release_cap_object_refs(&c);
                }
                return context.x[0] = EBADF as u64;
            }

            let reply_msg = IpcMessage::new(reply_label, data, transfer_handle);
            let packed = pack_ipc_msg_bytes(&reply_msg);
            let woken = sched.wake_process(auth.client_pid, |client_proc| {
                let out_buf = match client_proc.ipc_block_state {
                    IpcBlockState::WaitingForReply { out_buf, .. } => out_buf,
                    _ => 0,
                };
                let recv_cap_h = if let Some(cap) = transferred_cap {
                    match client_proc.cap_table.insert(cap) {
                        Ok(h) => {
                            if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(client_proc.pid) {
                                let _ = ns.table.insert_at(cap_handle_index(h), cap);
                            }
                            h as u64
                        }
                        Err(_) => {
                            release_cap_object_refs(&cap);
                            0
                        }
                    }
                } else {
                    0
                };
                client_proc.context.x[1] = recv_cap_h;
                if out_buf != 0 {
                    client_proc.context.x[0] = match client_proc.address_space.copy_to_user(out_buf, &packed) {
                        Ok(()) => 0,
                        Err(e) => e as u64,
                    };
                } else {
                    client_proc.context.x[0] = (reply_label & 0x7FFF_FFFF_FFFF_FFFF) as u64;
                    client_proc.context.x[2] = reply_msg.data[0];
                    client_proc.context.x[3] = reply_msg.data[1];
                    client_proc.context.x[4] = reply_msg.data[2];
                }
            });
            if woken { 0 } else { EBADF }
        }

        SYS_NOTIFY_CREATE => {
            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let pol = enforce_policy(
                caller_pid,
                is_sandboxed,
                Resource::Syscall(SYS_NOTIFY_CREATE as u32),
                CapRights::ALL,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }
            let notif_create_res = NOTIFICATION_REGISTRY.lock_irqsave().create_notification();
            match notif_create_res {
                Ok(nid) => {
                    let cap = Capability::new(CapType::Notification(nid), CapRights::ALL, caller_pid as u64);
                    match proc.cap_table.insert(cap) {
                        Ok(h) => {
                            if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(caller_pid) {
                                let _ = ns.table.insert_at(cap_handle_index(h), cap);
                            }
                            h as i64
                        }
                        Err(e) => {
                            let _ = NOTIFICATION_REGISTRY.lock_irqsave().destroy_notification(nid);
                            e
                        }
                    }
                }
                Err(e) => e,
            }
        }

        SYS_NOTIFY_SIGNAL => {
            let notif_h = arg0 as u32;
            let bits = arg1;
            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let notif_id = match proc.cap_table.get(notif_h) {
                Ok(cap) => {
                    if !cap.rights.contains(CapRights::WRITE) {
                        return context.x[0] = EPERM as u64;
                    }
                    match cap.cap_type {
                        CapType::Notification(id) => id,
                        _ => return context.x[0] = EINVAL as u64,
                    }
                }
                Err(e) => return context.x[0] = e as u64,
            };
            let pol = enforce_policy(
                caller_pid,
                is_sandboxed,
                Resource::Endpoint(notif_id),
                CapRights::WRITE,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            let sig_res = NOTIFICATION_REGISTRY
                .lock_irqsave()
                .signal_and_collect_wakes(notif_id, bits);
            match sig_res {
                Ok(wakes) => {
                    for (wpid, wseq, matched) in wakes {
                        sched.wake_process(wpid, |wp| {
                            let out_buf = match wp.ipc_block_state {
                                IpcBlockState::NotifyWait { seq, out_buf, .. } if seq == wseq => out_buf,
                                _ => 0,
                            };
                            if out_buf != 0 {
                                wp.context.x[0] = match wp
                                    .address_space
                                    .copy_to_user(out_buf, &matched.to_le_bytes())
                                {
                                    Ok(()) => (matched & 0x7FFF_FFFF_FFFF_FFFF) as u64,
                                    Err(e) => e as u64,
                                };
                            } else {
                                wp.context.x[0] = (matched & 0x7FFF_FFFF_FFFF_FFFF) as u64;
                                wp.context.x[1] = matched;
                            }
                        });
                    }
                    0
                }
                Err(e) => e,
            }
        }

        SYS_NOTIFY_WAIT => {
            // arg0=notif_h, arg1=clear_mask, arg2=timeout_arg (IPC_FLAG_NONBLOCK = nonblocking poll), arg3=out_bits_ptr
            let notif_h = arg0 as u32;
            let clear_mask = arg1;
            let (nonblocking, deadline_tick) = decode_ipc_timeout(arg2);
            let out_ptr = arg3 as usize;

            if out_ptr != 0 {
                let map_rc = check_mapped_user_range(out_ptr, core::mem::size_of::<u64>());
                if map_rc != 0 {
                    return context.x[0] = map_rc as u64;
                }
            }

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let receiver_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let notif_id = match proc.cap_table.get(notif_h) {
                Ok(cap) => {
                    if !cap.rights.contains(CapRights::READ) {
                        return context.x[0] = EPERM as u64;
                    }
                    match cap.cap_type {
                        CapType::Notification(id) => id,
                        _ => return context.x[0] = EINVAL as u64,
                    }
                }
                Err(e) => return context.x[0] = e as u64,
            };
            let pol = enforce_policy(
                receiver_pid,
                is_sandboxed,
                Resource::Endpoint(notif_id),
                CapRights::READ,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            let ipc_seq = next_ipc_seq();
            let wait_res = NOTIFICATION_REGISTRY.lock_irqsave().wait_or_queue(
                receiver_pid,
                notif_id,
                clear_mask,
                ipc_seq,
                nonblocking,
            );
            match wait_res {
                Ok(NotifyWaitResult::Delivered(bits)) => {
                    if out_ptr != 0 {
                        if let Err(e) = proc.address_space.copy_to_user(out_ptr, &bits.to_le_bytes()) {
                            return context.x[0] = e as u64;
                        }
                    }
                    context.x[1] = bits;
                    (bits & 0x7FFF_FFFF_FFFF_FFFF) as i64
                }
                Ok(NotifyWaitResult::Queued) => {
                    proc.ipc_seq = ipc_seq;
                    proc.ipc_block_state = IpcBlockState::NotifyWait {
                        notif_id,
                        seq: ipc_seq,
                        out_buf: out_ptr,
                    };
                    proc.ipc_deadline_tick = deadline_tick;
                    let outcome = sched.block_current_and_schedule(context);
                    drop(sched);
                    finish_block_outcome(outcome, context, -11);
                    return;
                }
                Err(e) => e,
            }
        }

        SYS_FORK => {
            let new_child_pid = PROCESS_MANAGER.lock_irqsave().allocate_pid();
            let mut sched = SCHEDULER.lock_irqsave();
            let fork_res = {
                let Some(parent) = sched.current_process_mut() else {
                    return context.x[0] = EPERM as u64;
                };
                // Snapshot exact live EL0 trap context onto parent before cloning CoW
                parent.context = *context;
                let pol = enforce_policy(
                    parent.pid,
                    parent.is_sandboxed,
                    Resource::Syscall(SYS_FORK as u32),
                    CapRights::ALL,
                    Some((AuditEventType::CapabilityGrant, new_child_pid)),
                );
                if pol != 0 {
                    return context.x[0] = pol as u64;
                }
                match parent.fork_cow(new_child_pid, "fork_child") {
                    Ok(mut cloned) => {
                        clone_fork_capabilities(parent, &mut cloned);
                        Ok(cloned)
                    }
                    Err(_) => Err(ENOMEM),
                }
            };
            let child = match fork_res {
                Ok(c) => c,
                Err(e) => return context.x[0] = e as u64,
            };
            {
                let mut reg = NAMESPACE_REGISTRY.lock_irqsave();
                if reg.find_namespace_idx(new_child_pid).is_none() {
                    let badge_mask = 0x00FF_FFFF_0000_0000 | (new_child_pid as u64);
                    let _ = reg.create_namespace(new_child_pid, badge_mask);
                }
                if let Ok(ns) = reg.get_mut(new_child_pid) {
                    ns.table = child.cap_table;
                }
            }
            let prio = child.priority;
            sched.add_process(child, prio);
            drop(sched);
            PROCESS_MANAGER.lock_irqsave().record_spawn();
            new_child_pid as i64
        }

        SYS_WAITPID => {
            let target_child_pid = arg0 as u32;
            let status_ptr = arg1 as usize;
            let nonblocking = (arg2 & SYS_WAIT_WNOHANG) != 0;

            if status_ptr != 0 {
                let map_rc = check_mapped_user_range(status_ptr, core::mem::size_of::<i32>());
                if map_rc != 0 {
                    return context.x[0] = map_rc as u64;
                }
            }

            let mut sched = SCHEDULER.lock_irqsave();
            let caller_pid = sched.current_process().map(|p| p.pid).unwrap_or(0);

            // Drop PROCESS_MANAGER before entering `else` / `block_current_and_schedule`.
            let reaped_now = {
                PROCESS_MANAGER.lock_irqsave().reap_child(caller_pid, target_child_pid)
            };
            if let Some((child_pid, exit_status)) = reaped_now
            {
                if status_ptr != 0 {
                    if let Some(proc) = sched.current_process_mut() {
                        if let Err(e) = proc
                            .address_space
                            .copy_to_user(status_ptr, &exit_status.to_le_bytes())
                        {
                            return context.x[0] = e as u64;
                        }
                    }
                }
                child_pid as i64
            } else if nonblocking {
                0
            } else if !sched.has_live_child_for_parent(caller_pid, target_child_pid) {
                ENOENT
            } else {
                if let Some(proc) = sched.current_process_mut() {
                    proc.ipc_block_state = IpcBlockState::WaitPid {
                        target_child_pid,
                        out_status_va: status_ptr,
                    };
                    proc.ipc_deadline_tick = None;
                }
                let outcome = sched.block_current_and_schedule(context);
                drop(sched);
                finish_block_outcome(outcome, context, -11);
                return;
            }
        }

        SYS_SPAWN => {
            // arg0: CapType::Shm handle containing verified INDBIN payload, arg1: explicit_len (or 0 = full shm size), arg2: sandbox_flag
            if arg0 == 0 {
                log_warn!("syscall", "SYS_SPAWN called from userspace without manifest/SHM: EPERM");
                return context.x[0] = EPERM as u64;
            }
            let shm_cap_h = arg0 as u32;
            let explicit_len = arg1 as usize;
            let sandbox_child = (arg2 & 1) != 0;

            let (caller_pid, caller_prio, is_sandboxed, shm_id) = {
                let sched = SCHEDULER.lock_irqsave();
                let Some(proc) = sched.current_process() else {
                    return context.x[0] = EPERM as u64;
                };
                let shm_id = match proc.cap_table.get(shm_cap_h) {
                    Ok(cap) => {
                        if !cap.rights.contains(CapRights::READ) {
                            return context.x[0] = EPERM as u64;
                        }
                        match cap.cap_type {
                            CapType::Shm(id) => id,
                            _ => return context.x[0] = EPERM as u64,
                        }
                    }
                    Err(e) => return context.x[0] = e as u64,
                };
                (proc.pid, proc.priority, proc.is_sandboxed, shm_id)
            };

            let pol = enforce_policy(
                caller_pid,
                is_sandboxed,
                Resource::Syscall(SYS_SPAWN as u32),
                CapRights::WRITE,
                Some((AuditEventType::CapabilityGrant, shm_id)),
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            let Ok((size_bytes, pages)) = SHM_REGISTRY.lock_irqsave().get_pages_snapshot(shm_id) else {
                return context.x[0] = EBADF as u64;
            };
            let read_len = if explicit_len == 0 { size_bytes } else { explicit_len };
            if read_len == 0 || read_len > size_bytes {
                return context.x[0] = EINVAL as u64;
            }
            let mut image = Vec::with_capacity(read_len);
            let mut remaining = read_len;
            for &phys in &pages {
                let chunk = core::cmp::min(PAGE_SIZE_4K, remaining);
                let ptr = phys_to_kernel_ptr::<u8>(phys);
                // SAFETY: `phys` belongs to live `ShmObject` mapped via `PHYS_DIRECT_MAP`.
                let slice = unsafe { core::slice::from_raw_parts(ptr, chunk) };
                image.extend_from_slice(slice);
                remaining -= chunk;
                if remaining == 0 {
                    break;
                }
            }
            if crate::loader::indbin::validate_indbin(&image).is_err() {
                return context.x[0] = EINVAL as u64;
            }
            let spawn_prio = if caller_prio > crate::task::Priority::Normal {
                crate::task::Priority::Normal
            } else {
                caller_prio
            };
            match crate::task::spawn_process_configured(
                "spawned",
                &image,
                spawn_prio,
                Some(caller_pid),
                |child| {
                    child.is_sandboxed = is_sandboxed || sandbox_child;
                },
            ) {
                Ok(cpid) => cpid as i64,
                Err(_) => ENOMEM,
            }
        }

        SYS_FB_INFO => {
            let cap_rc = verify_device_read_cap(arg0 as u32, 1);
            if cap_rc != 0 {
                return context.x[0] = cap_rc as u64;
            }
            let out_ptr = arg1 as usize;
            let map_rc = check_mapped_user_range(out_ptr, core::mem::size_of::<SyscallFbInfo>());
            if map_rc != 0 {
                return context.x[0] = map_rc as u64;
            }
            let info = if env!("INDK_PLATFORM") == "hanoip" {
                let w = crate::hal::HANOIP_PANEL_WIDTH as u32;
                let h = crate::hal::HANOIP_PANEL_HEIGHT as u32;
                let pitch = w * 4;
                SyscallFbInfo {
                    width: w,
                    height: h,
                    pitch,
                    bpp: 32,
                    phys_base: crate::hal::HANOIP_SPLASH_FB_PRIMARY as u64,
                    size_bytes: (pitch as u64) * (h as u64),
                }
            } else {
                let fb = crate::driver_framework::FramebufferDriver::new(1, 0, 1024, 768);
                SyscallFbInfo {
                    width: fb.width,
                    height: fb.height,
                    pitch: fb.pitch,
                    bpp: fb.bpp as u32,
                    phys_base: 0,
                    size_bytes: fb.framebuffer_size_bytes() as u64,
                }
            };
            match copy_to_user(out_ptr, struct_as_bytes(&info)) {
                Ok(()) => 0,
                Err(e) => e,
            }
        }

        SYS_FS_OPEN => {
            let path_ptr = arg0 as usize;
            let path_len = arg1 as usize;
            let flags = arg2;
            let perms = (arg3 & 0x0FFF) as u16;
            let is_sandboxed = current_proc_sandbox_flag(pid);
            let rw_bits = flags & 3;
            let want_write = rw_bits == crate::fs::persist::VFS_O_WRONLY
                || rw_bits == crate::fs::persist::VFS_O_RDWR
                || (flags & (crate::fs::persist::VFS_O_CREAT | crate::fs::persist::VFS_O_TRUNC | crate::fs::persist::VFS_O_APPEND)) != 0;
            let pol_rights = if want_write {
                CapRights::from_bits(CapRights::READ.bits() | CapRights::WRITE.bits())
            } else {
                CapRights::READ
            };
            let pol_rc = enforce_policy(pid, is_sandboxed, Resource::Syscall(SYS_FS_OPEN as u32), pol_rights, None);
            if pol_rc != 0 {
                return context.x[0] = pol_rc as u64;
            }
            let name = match copy_user_filename(path_ptr, path_len) {
                Ok(n) => n,
                Err(e) => return context.x[0] = e as u64,
            };
            match crate::fs::persist::vfs_fd_open(pid, &name, flags, perms) {
                Ok((slot_idx, inode_num)) => {
                    let cap = Capability::new(CapType::File(inode_num as u64), pol_rights, slot_idx as u64);
                    let inserted = {
                        let mut sched = SCHEDULER.lock_irqsave();
                        if let Some(proc) = sched.current_process_mut() {
                            match proc.cap_table.insert(cap) {
                                Ok(h) => {
                                    if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(pid) {
                                        let _ = ns.table.insert_at(cap_handle_index(h), cap);
                                    }
                                    Ok(h)
                                }
                                Err(e) => Err(e),
                            }
                        } else {
                            Err(EPERM)
                        }
                    };
                    match inserted {
                        Ok(handle) => handle as i64,
                        Err(e) => {
                            let _ = crate::fs::persist::vfs_fd_close(pid, slot_idx);
                            e
                        }
                    }
                }
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_READ => {
            let cap_handle = arg0 as CapHandle;
            let out_ptr = arg1 as usize;
            let req_len = (arg2 as usize).min(64 * 1024);
            let slot_idx = match lookup_file_cap(pid, cap_handle, false) {
                Ok(s) => s,
                Err(e) => return context.x[0] = e as u64,
            };
            let rc = check_mapped_user_range_with_perm(out_ptr, req_len, true);
            if rc != 0 {
                return context.x[0] = rc as u64;
            }
            let mut kbuf = vec![0u8; req_len];
            match crate::fs::persist::vfs_fd_read(pid, slot_idx, &mut kbuf) {
                Ok(n) => {
                    if let Err(e) = copy_to_user(out_ptr, &kbuf[..n]) {
                        e
                    } else {
                        n as i64
                    }
                }
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_WRITE => {
            let cap_handle = arg0 as CapHandle;
            let in_ptr = arg1 as usize;
            let req_len = (arg2 as usize).min(64 * 1024);
            let slot_idx = match lookup_file_cap(pid, cap_handle, true) {
                Ok(s) => s,
                Err(e) => return context.x[0] = e as u64,
            };
            let mut kbuf = vec![0u8; req_len];
            if let Err(e) = copy_from_user(in_ptr, &mut kbuf) {
                return context.x[0] = e as u64;
            }
            match crate::fs::persist::vfs_fd_write(pid, slot_idx, &kbuf) {
                Ok(n) => n as i64,
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_CLOSE => {
            let cap_handle = arg0 as CapHandle;
            let slot_idx = {
                let mut sched = SCHEDULER.lock_irqsave();
                let Some(proc) = sched.current_process_mut() else {
                    return context.x[0] = EPERM as u64;
                };
                match proc.cap_table.get(cap_handle) {
                    Ok(cap) if matches!(cap.cap_type, CapType::File(_)) => {
                        let b = cap.badge as usize;
                        let _ = proc.cap_table.drop_slot(cap_handle);
                        if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(pid) {
                            let _ = ns.table.drop_slot(cap_handle);
                        }
                        b
                    }
                    _ => return context.x[0] = EBADF as u64,
                }
            };
            match crate::fs::persist::vfs_fd_close(pid, slot_idx) {
                Ok(()) => 0,
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_STAT => {
            let path_ptr = arg0 as usize;
            let path_len = arg1 as usize;
            let out_ptr = arg2 as usize;
            let name = match copy_user_filename(path_ptr, path_len) {
                Ok(n) => n,
                Err(e) => return context.x[0] = e as u64,
            };
            let rc = check_mapped_user_range_with_perm(out_ptr, core::mem::size_of::<SyscallFsStat>(), true);
            if rc != 0 {
                return context.x[0] = rc as u64;
            }
            match crate::fs::persist::vfs_stat(pid, &name) {
                Ok(st) => {
                    let health = crate::fs::persist::persist_health();
                    let out = SyscallFsStat {
                        inode_num: st.inode_num as u64,
                        size_bytes: st.size_bytes,
                        free_blocks: health.free_blocks,
                        total_blocks: health.total_blocks,
                        is_dir: if st.is_dir { 1 } else { 0 },
                        perms: st.perms as u32,
                        owner_pid: st.owner_pid,
                        free_inodes: health.free_inodes,
                    };
                    match copy_to_user(out_ptr, struct_as_bytes(&out)) {
                        Ok(()) => 0,
                        Err(e) => e,
                    }
                }
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_MKDIR => {
            let path_ptr = arg0 as usize;
            let path_len = arg1 as usize;
            let perms = (arg2 & 0x0FFF) as u16;
            let is_sandboxed = current_proc_sandbox_flag(pid);
            let pol_rc = enforce_policy(pid, is_sandboxed, Resource::Syscall(SYS_FS_MKDIR as u32), CapRights::WRITE, None);
            if pol_rc != 0 {
                return context.x[0] = pol_rc as u64;
            }
            let name = match copy_user_filename(path_ptr, path_len) {
                Ok(n) => n,
                Err(e) => return context.x[0] = e as u64,
            };
            match crate::fs::persist::vfs_mkdir(pid, &name, perms) {
                Ok(st) => st.inode_num as i64,
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_UNLINK => {
            let path_ptr = arg0 as usize;
            let path_len = arg1 as usize;
            let is_sandboxed = current_proc_sandbox_flag(pid);
            let pol_rc = enforce_policy(pid, is_sandboxed, Resource::Syscall(SYS_FS_UNLINK as u32), CapRights::WRITE, None);
            if pol_rc != 0 {
                return context.x[0] = pol_rc as u64;
            }
            let name = match copy_user_filename(path_ptr, path_len) {
                Ok(n) => n,
                Err(e) => return context.x[0] = e as u64,
            };
            match crate::fs::persist::vfs_unlink(pid, &name) {
                Ok(true) => 0,
                Ok(false) => ENOENT,
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_RENAME => {
            let old_ptr = arg0 as usize;
            let old_len = arg1 as usize;
            let new_ptr = arg2 as usize;
            let new_len = arg3 as usize;
            let old_name = match copy_user_filename(old_ptr, old_len) {
                Ok(n) => n,
                Err(e) => return context.x[0] = e as u64,
            };
            let new_name = match copy_user_filename(new_ptr, new_len) {
                Ok(n) => n,
                Err(e) => return context.x[0] = e as u64,
            };
            match crate::fs::persist::vfs_rename(pid, &old_name, &new_name) {
                Ok(_) => 0,
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_READDIR => {
            let out_ptr = arg0 as usize;
            let max_entries = (arg1 as usize).min(64);
            let bytes = max_entries.saturating_mul(core::mem::size_of::<SyscallDirEntry>());
            let rc = check_mapped_user_range_with_perm(out_ptr, bytes, true);
            if rc != 0 {
                return context.x[0] = rc as u64;
            }
            let mut raw = [crate::fs::indfs::IndFsDirEntry {
                inode_num: 0,
                is_dir: false,
                perms: 0,
                owner_pid: 0,
                size_bytes: 0,
                name: [0u8; 24],
                name_len: 0,
            }; 64];
            match crate::fs::persist::vfs_readdir(&mut raw[..max_entries]) {
                Ok(cnt) => {
                    let elem_sz = core::mem::size_of::<SyscallDirEntry>();
                    for i in 0..cnt {
                        let e = SyscallDirEntry {
                            name: raw[i].name,
                            name_len: raw[i].name_len,
                            is_dir: if raw[i].is_dir { 1 } else { 0 },
                            perms: raw[i].perms,
                            size_bytes: raw[i].size_bytes.min(u32::MAX as u64) as u32,
                        };
                        if let Err(err) = copy_to_user(out_ptr + i * elem_sz, struct_as_bytes(&e)) {
                            return context.x[0] = err as u64;
                        }
                    }
                    cnt as i64
                }
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_FS_SYNC => {
            match crate::fs::persist::vfs_sync() {
                Ok(()) => 0,
                Err(e) => map_fs_errno(e),
            }
        }

        SYS_TOUCH_POLL => {
            let cap_rc = verify_device_read_cap(arg0 as u32, 2);
            if cap_rc != 0 {
                return context.x[0] = cap_rc as u64;
            }
            let out_ptr = arg1 as usize;
            let map_rc = check_mapped_user_range(out_ptr, core::mem::size_of::<SyscallTouchEvent>());
            if map_rc != 0 {
                return context.x[0] = map_rc as u64;
            }
            let popped = UX_INPUT_QUEUE.lock_irqsave().pop_event();
            let (rc, ev_out) = match popped {
                Some(ev) => (
                    1,
                    SyscallTouchEvent {
                        event_type: ev.event_type as u32,
                        x_or_code: ev.code as i32,
                        y_or_value: ev.value,
                        flags: ev.buttons as u32,
                    },
                ),
                None => (
                    0,
                    SyscallTouchEvent {
                        event_type: 0,
                        x_or_code: 0,
                        y_or_value: 0,
                        flags: 0,
                    },
                ),
            };
            match copy_to_user(out_ptr, struct_as_bytes(&ev_out)) {
                Ok(()) => rc,
                Err(e) => e,
            }
        }

        SYS_SHM_CREATE => {
            let size_bytes = arg0 as usize;
            let rights_req = if arg1 == 0 {
                CapRights::ALL
            } else {
                CapRights::from_bits((arg1 as u32) & CapRights::ALL.bits())
            };

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let pol = enforce_policy(
                caller_pid,
                is_sandboxed,
                Resource::Syscall(SYS_SHM_CREATE as u32),
                CapRights::WRITE,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            let shm_id = match SHM_REGISTRY.lock_irqsave().create(caller_pid, size_bytes) {
                Ok(id) => id,
                Err(e) => return context.x[0] = e as u64,
            };
            let cap = Capability::new(CapType::Shm(shm_id), rights_req, caller_pid as u64);
            match proc.cap_table.insert(cap) {
                Ok(h) => {
                    if let Ok(ns) = NAMESPACE_REGISTRY.lock_irqsave().get_mut(caller_pid) {
                        let _ = ns.table.insert_at(cap_handle_index(h), cap);
                    }
                    h as i64
                }
                Err(e) => {
                    let _ = SHM_REGISTRY.lock_irqsave().release_cap(shm_id);
                    e
                }
            }
        }

        SYS_SHM_MAP => {
            // arg0: Shm or MemoryRegion cap handle, arg1: page-aligned VA (or 0 to auto-allocate VA), arg2: prot (0 = cap default)
            let cap_handle = arg0 as u32;
            let req_virt = arg1 as usize;
            let prot_raw = arg2;

            if (prot_raw & !PROT_VALID_MASK) != 0 {
                return context.x[0] = EINVAL as u64;
            }
            if (prot_raw & PROT_EXEC) != 0 {
                return context.x[0] = EACCES as u64;
            }

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let cap_slot = cap_handle_index(cap_handle);

            let (cap_type, cap_rights) = match proc.cap_table.get(cap_handle) {
                Ok(cap) => {
                    if !cap.rights.contains(CapRights::READ) {
                        return context.x[0] = EPERM as u64;
                    }
                    (cap.cap_type, cap.rights)
                }
                Err(err) => return context.x[0] = err as u64,
            };

            let req_write = if prot_raw == 0 {
                cap_rights.contains(CapRights::WRITE)
            } else {
                if (prot_raw & PROT_WRITE) != 0 && !cap_rights.contains(CapRights::WRITE) {
                    return context.x[0] = EPERM as u64;
                }
                (prot_raw & PROT_WRITE) != 0
            };

            let pol_rights = if req_write {
                CapRights::READ.union(CapRights::WRITE)
            } else {
                CapRights::READ
            };
            let pol = enforce_policy(caller_pid, is_sandboxed, Resource::Any, pol_rights, None);
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            let pte_flags = if req_write {
                PageTableFlags::USER_DATA
            } else {
                PageTableFlags(PageTableFlags::USER_COW.0 & !PTE_COW)
            };

            match cap_type {
                CapType::MemoryRegion { base, size } => {
                    if size == 0 || size % PAGE_SIZE_4K != 0 || base % PAGE_SIZE_4K != 0 {
                        return context.x[0] = EINVAL as u64;
                    }
                    if req_virt == 0 || req_virt % PAGE_SIZE_4K != 0 {
                        // Preserve historical M2/M3 behavior: VA=0 rejects NULL-trap zone on fixed MemoryRegion map
                        return context.x[0] = if req_virt == 0 { EFAULT } else { EINVAL } as u64;
                    }
                    let Some(end_addr) = req_virt.checked_add(size - 1) else {
                        return context.x[0] = EFAULT as u64;
                    };
                    if !is_valid_user_address(req_virt) || !is_valid_user_address(end_addr) {
                        return context.x[0] = EFAULT as u64;
                    }
                    let pages = size / PAGE_SIZE_4K;
                    for i in 0..pages {
                        if proc.address_space.translate(req_virt + i * PAGE_SIZE_4K).is_some() {
                            return context.x[0] = EINVAL as u64;
                        }
                    }
                    for i in 0..pages {
                        let u_v = req_virt + i * PAGE_SIZE_4K;
                        let u_p = base + i * PAGE_SIZE_4K;
                        if proc.address_space.map_user_shared(u_v, u_p, pte_flags).is_err() {
                            for r in 0..i {
                                let _ = proc.address_space.unmap_user(req_virt + r * PAGE_SIZE_4K);
                            }
                            return context.x[0] = ENOMEM as u64;
                        }
                    }
                    // SAFETY: Flush translation updates across EL0/EL1.
                    unsafe {
                        core::arch::asm!("dsb ish", "isb", options(nostack));
                    }
                    req_virt as i64
                }
                CapType::Shm(shm_id) => {
                    let Ok((size, phys_pages)) = SHM_REGISTRY.lock_irqsave().get_pages_snapshot(shm_id) else {
                        return context.x[0] = EBADF as u64;
                    };
                    let num_pages = phys_pages.len();
                    let virt_addr = if req_virt == 0 {
                        match proc
                            .address_space
                            .find_free_user_range_from(USER_MMAP_BASE, num_pages)
                        {
                            Ok(va) => va,
                            Err(_) => return context.x[0] = ENOMEM as u64,
                        }
                    } else {
                        if req_virt % PAGE_SIZE_4K != 0 {
                            return context.x[0] = EINVAL as u64;
                        }
                        let Some(end_addr) = req_virt.checked_add(size - 1) else {
                            return context.x[0] = EFAULT as u64;
                        };
                        if !is_valid_user_address(req_virt) || !is_valid_user_address(end_addr) {
                            return context.x[0] = EFAULT as u64;
                        }
                        for i in 0..num_pages {
                            if proc.address_space.translate(req_virt + i * PAGE_SIZE_4K).is_some() {
                                return context.x[0] = EINVAL as u64;
                            }
                        }
                        req_virt
                    };

                    if let Err(e) = SHM_REGISTRY.lock_irqsave().record_mapping(
                        shm_id,
                        caller_pid,
                        virt_addr,
                        cap_slot,
                    ) {
                        return context.x[0] = e as u64;
                    }

                    for (i, &phys) in phys_pages.iter().enumerate() {
                        let u_v = virt_addr + i * PAGE_SIZE_4K;
                        if proc.address_space.map_user_shared(u_v, phys, pte_flags).is_err() {
                            for r in 0..i {
                                let _ = proc.address_space.unmap_user(virt_addr + r * PAGE_SIZE_4K);
                            }
                            let shm_rollback = SHM_REGISTRY
                                .lock_irqsave()
                                .take_mapping_for_unmap(caller_pid, virt_addr, size);
                            if let Some((sid, pgs)) = shm_rollback {
                                SHM_REGISTRY
                                    .lock_irqsave()
                                    .finish_unmap_and_maybe_destroy(sid, &pgs);
                            }
                            return context.x[0] = ENOMEM as u64;
                        }
                    }
                    // SAFETY: Flush translation updates across EL0/EL1.
                    unsafe {
                        core::arch::asm!("dsb ish", "isb", options(nostack));
                    }
                    virt_addr as i64
                }
                _ => EPERM,
            }
        }

        SYS_SHM_UNMAP => {
            let va = arg0 as usize;
            let size_bytes = arg1 as usize;
            if size_bytes == 0 || va % PAGE_SIZE_4K != 0 || size_bytes % PAGE_SIZE_4K != 0 {
                return context.x[0] = EINVAL as u64;
            }
            if validate_user_buffer(va, size_bytes).is_err() {
                return context.x[0] = EFAULT as u64;
            }
            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            let page_count = size_bytes / PAGE_SIZE_4K;

            let shm_taken = SHM_REGISTRY
                .lock_irqsave()
                .take_mapping_for_unmap(caller_pid, va, size_bytes);
            if let Some((shm_id, pages)) = shm_taken {
                let _ = proc.address_space.unmap_user_shared_exact(va, page_count);
                SHM_REGISTRY
                    .lock_irqsave()
                    .finish_unmap_and_maybe_destroy(shm_id, &pages);
                0
            } else {
                match proc.address_space.munmap_range(va, size_bytes) {
                    Ok(_) => 0,
                    Err(_) => EINVAL,
                }
            }
        }

        SYS_MMAP => {
            // arg0: va_hint (0 = kernel chooses), arg1: size_bytes (page aligned), arg2: prot (READ | WRITE | EXEC; 0 => RW)
            let va_hint = arg0 as usize;
            let size_bytes = arg1 as usize;
            let prot_raw = if arg2 == 0 { PROT_READ | PROT_WRITE } else { arg2 };

            if size_bytes == 0 || size_bytes % PAGE_SIZE_4K != 0 || (prot_raw & !PROT_VALID_MASK) != 0 {
                return context.x[0] = EINVAL as u64;
            }
            // Strict W^X enforcement: cannot map both WRITE and EXEC simultaneously
            if (prot_raw & PROT_WRITE) != 0 && (prot_raw & PROT_EXEC) != 0 {
                return context.x[0] = EACCES as u64;
            }

            let mut raw_flags = PageTableFlags::USER_DATA.0 & !PTE_UXN;
            if (prot_raw & PROT_WRITE) == 0 {
                raw_flags = (raw_flags & !(0b11 << 6)) | PTE_AP_RO_USER;
            }
            if (prot_raw & PROT_EXEC) == 0 {
                raw_flags |= PTE_UXN;
            }
            raw_flags |= PTE_PXN | PTE_NG;
            let flags = PageTableFlags(raw_flags);

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;
            let is_sandboxed = proc.is_sandboxed;
            let pol = enforce_policy(
                caller_pid,
                is_sandboxed,
                Resource::Syscall(SYS_MMAP as u32),
                CapRights::READ,
                None,
            );
            if pol != 0 {
                return context.x[0] = pol as u64;
            }

            match proc.address_space.mmap_anonymous(va_hint, size_bytes, flags) {
                Ok(va) => va as i64,
                Err(crate::mm::MemoryError::PermissionDenied) => EINVAL,
                Err(_) => ENOMEM,
            }
        }

        SYS_MUNMAP => {
            let va = arg0 as usize;
            let size_bytes = arg1 as usize;
            if size_bytes == 0 || va % PAGE_SIZE_4K != 0 || size_bytes % PAGE_SIZE_4K != 0 {
                return context.x[0] = EINVAL as u64;
            }
            if validate_user_buffer(va, size_bytes).is_err() {
                return context.x[0] = EFAULT as u64;
            }

            let mut sched = SCHEDULER.lock_irqsave();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let caller_pid = proc.pid;

            let shm_taken = SHM_REGISTRY
                .lock_irqsave()
                .take_mapping_for_unmap(caller_pid, va, size_bytes);
            if let Some((shm_id, pages)) = shm_taken {
                let _ = proc
                    .address_space
                    .unmap_user_shared_exact(va, size_bytes / PAGE_SIZE_4K);
                SHM_REGISTRY
                    .lock_irqsave()
                    .finish_unmap_and_maybe_destroy(shm_id, &pages);
                return context.x[0] = 0;
            }

            match proc.address_space.munmap_range(va, size_bytes) {
                Ok(_) => 0,
                Err(crate::mm::MemoryError::InvalidFrameAddress(_)) => EINVAL,
                Err(_) => EFAULT,
            }
        }

        SYS_TIME_GET => {
            let out_ptr = arg0 as usize;
            let map_rc = check_mapped_user_range(out_ptr, core::mem::size_of::<SyscallTimeInfo>());
            if map_rc != 0 {
                return context.x[0] = map_rc as u64;
            }
            let snap = crate::time::snapshot_now();
            let (tz_offset_sec, clock_24h) = crate::time::current_tz_and_format();
            let info = SyscallTimeInfo {
                utc_epoch_sec: snap.utc_epoch_sec,
                monotonic_ms: snap.monotonic_ms,
                cntfrq_hz: snap.cntfrq_hz,
                subsec_ms: snap.subsec_ms,
                tz_offset_sec,
                source_kind: snap.source.code(),
                clock_24h: if clock_24h { 1 } else { 0 },
                wall_valid: if snap.source.is_valid_wall_clock() { 1 } else { 0 },
                _pad: [0; 2],
            };
            match copy_to_user(out_ptr, struct_as_bytes(&info)) {
                Ok(()) => 0,
                Err(e) => e,
            }
        }

        _ => {
            log_warn!("syscall", "Unknown syscall number: {}", syscall_num);
            ENOSYS
        }
    };

    context.x[0] = ret as u64;
}

/// Self-verification of capability-gated UX syscalls (`DEBT-01` / `DEF-001`):
/// exercises `SYS_FB_INFO`, `SYS_TOUCH_POLL`, and `SYS_SHM_MAP` via `handle_syscall`.
pub fn run_debt01_ux_syscall_verification() {
    use crate::capability::Capability;
    use crate::driver_framework::InputEventType;
    use crate::mm::address_space::{AddressSpace, PHYS_DIRECT_MAP};
    use crate::mm::page_table::{PageTableFlags, PAGE_SIZE_4K};
    use crate::mm::{FRAME_ALLOCATOR, SLAB_ALLOCATOR};
    use crate::task::process::{IpcBlockState, Process, ProcessState, DEFAULT_SYSCALL_MASK};
    use crate::task::scheduler::Priority;

    // SAFETY: Save active TTBR0_EL1 before temporarily activating isolated test address space.
    let saved_ttbr0: u64 = unsafe {
        let val: u64;
        core::arch::asm!("mrs {}, ttbr0_el1", out(reg) val, options(nostack));
        val
    };

    let scratch_phys = SLAB_ALLOCATOR
        .lock()
        .allocate(PAGE_SIZE_4K)
        .expect("DEBT-01 scratch page alloc");
    let shm_frame = FRAME_ALLOCATOR
        .lock_irqsave()
        .alloc_frame()
        .expect("DEBT-01 SHM frame alloc");
    let shm_phys = shm_frame.addr();

    let mut space = AddressSpace::new(99).expect("DEBT-01 ASID 99 alloc");
    let scratch_va: usize = 0x0050_0000;
    let shm_va: usize = 0x0052_0000;
    space
        .map_user(scratch_va, scratch_phys, PageTableFlags::USER_DATA)
        .expect("Map DEBT-01 scratch user buffer");

    let mut test_proc = Process {
        pid: 99,
        parent_pid: None,
        name: "uxd-debt01-probe",
        state: ProcessState::Running,
        priority: Priority::Interactive,
        address_space: space,
        context: UserContext::empty(),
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

    let fb_cap = test_proc
        .cap_table
        .insert(Capability::new(CapType::Device(1), CapRights::READ, 0))
        .expect("Mint FB device cap");
    let touch_cap = test_proc
        .cap_table
        .insert(Capability::new(CapType::Device(2), CapRights::READ, 0))
        .expect("Mint Touch device cap");
    let no_read_cap = test_proc
        .cap_table
        .insert(Capability::new(CapType::Device(2), CapRights::NONE, 0))
        .expect("Mint no-read cap");
    let shm_cap = test_proc
        .cap_table
        .insert(Capability::new(
            CapType::MemoryRegion {
                base: shm_phys,
                size: 4 * PAGE_SIZE_4K,
            },
            CapRights::READ.union(CapRights::WRITE),
            0,
        ))
        .expect("Mint SHM region cap");

    test_proc.address_space.activate();
    SCHEDULER.lock_irqsave().set_current(Some(test_proc));

    let mut ctx = UserContext::empty();
    ctx.x[8] = SYS_FB_INFO;
    ctx.x[0] = 0xBEEF;
    ctx.x[1] = scratch_va as u64;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, EBADF);

    ctx.x[8] = SYS_FB_INFO;
    ctx.x[0] = no_read_cap as u64;
    ctx.x[1] = scratch_va as u64;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, EPERM);

    ctx.x[8] = SYS_FB_INFO;
    ctx.x[0] = fb_cap as u64;
    ctx.x[1] = 0x0000_1000;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, EFAULT);

    ctx.x[8] = SYS_FB_INFO;
    ctx.x[0] = fb_cap as u64;
    ctx.x[1] = scratch_va as u64;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, 0);
    // SAFETY: scratch_va was mapped RW at 0x0050_0000 in active TTBR0_EL1.
    let fb_info = unsafe { core::ptr::read_unaligned(scratch_va as *const SyscallFbInfo) };
    assert!(fb_info.width > 0 && fb_info.height > 0 && fb_info.bpp == 32);

    let ev_va = scratch_va + 64;
    ctx.x[8] = SYS_TOUCH_POLL;
    ctx.x[0] = fb_cap as u64;
    ctx.x[1] = ev_va as u64;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, EPERM);

    ctx.x[8] = SYS_TOUCH_POLL;
    ctx.x[0] = touch_cap as u64;
    ctx.x[1] = ev_va as u64;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, 0);

    assert!(push_ux_input_event(InputEventType::MouseMove, 420, 1280, 1));
    ctx.x[8] = SYS_TOUCH_POLL;
    ctx.x[0] = touch_cap as u64;
    ctx.x[1] = ev_va as u64;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, 1);
    // SAFETY: ev_va is inside the mapped user scratch page in active TTBR0_EL1.
    let touch_ev = unsafe { core::ptr::read_unaligned(ev_va as *const SyscallTouchEvent) };
    assert_eq!(touch_ev.x_or_code, 420);
    assert_eq!(touch_ev.y_or_value, 1280);
    assert_eq!(touch_ev.flags, 1);

    ctx.x[8] = SYS_SHM_MAP;
    ctx.x[0] = shm_cap as u64;
    ctx.x[1] = 0x0001_0000;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, EFAULT);

    ctx.x[8] = SYS_SHM_MAP;
    ctx.x[0] = shm_cap as u64;
    ctx.x[1] = shm_va as u64;
    ctx.x[2] = 0;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as usize, shm_va);

    // SAFETY: shm_va..shm_va+16384 is mapped to shm_phys via SYS_SHM_MAP; PHYS_DIRECT_MAP exposes shm_phys.
    unsafe {
        let u_ptr = (shm_va + PAGE_SIZE_4K) as *mut u32;
        u_ptr.write_volatile(0xCAFE_BABE);
        let k_ptr = (PHYS_DIRECT_MAP + shm_phys + PAGE_SIZE_4K) as *const u32;
        assert_eq!(k_ptr.read_volatile(), 0xCAFE_BABE);
    }

    let mut restored_proc = SCHEDULER.lock_irqsave().take_current().expect("Reclaim test proc");
    let asid = restored_proc.address_space.asid();
    for i in 0..4 {
        let _ = restored_proc
            .address_space
            .page_table_mut()
            .unmap_page_4k_asid(shm_va + i * PAGE_SIZE_4K, asid);
    }
    restored_proc.address_space.destroy();
    // SAFETY: Restore saved caller TTBR0_EL1 after tearing down temporary ASID 99 page tables.
    unsafe {
        core::arch::asm!("dsb ishst", "msr ttbr0_el1, {}", "isb", in(reg) saved_ttbr0, options(nostack));
    }
    FRAME_ALLOCATOR
        .lock_irqsave()
        .free_frame(shm_frame)
        .expect("Free DEBT-01 SHM frame");

    crate::println!(
        "[STAGE:153_DEBT01_UX_SYSCALLS_PASS] DEBT-01 UX syscalls verified (FB={}x{} Pitch={}, TouchPoll, SHM 4x4K RW)",
        fb_info.width,
        fb_info.height,
        fb_info.pitch
    );
}

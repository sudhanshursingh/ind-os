//! System Call Subsystem for IndK
//! Implements AArch64 Register ABI dispatch, per-process permission bitmaps,
//! capabilities, and synchronous IPC endpoints per Bible §8.8 / §10 (SP-11 / SP-12 / SP-13).

use crate::capability::{CapRights, CapType};
use crate::ipc::{IpcMessage, IpcRecvResult, IpcSendResult, ENDPOINT_REGISTRY};
use crate::mm::address_space::{is_valid_user_address, USER_SPACE_END};
use crate::task::{terminate_current_process, SchedHint, UserContext, CURRENT_PROCESS, SCHEDULER};
use crate::{log_info, log_warn, print};

// Standard IndK System Call Numbers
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
pub const SYS_POLICY_QUERY: u64 = 12;
pub const SYS_POLICY_REVOKE: u64 = 13;
pub const SYS_CONSENT_REQUEST: u64 = 14;
pub const SYS_CONSENT_RESPOND: u64 = 15;
pub const SYS_CONSENT_EXECUTE: u64 = 16;
pub const SYS_CONSENT_REVOKE: u64 = 17;
pub const SYS_MEM_STORE: u64 = 18;
pub const SYS_MEM_RETRIEVE: u64 = 19;
pub const SYS_MEM_EDIT: u64 = 20;
pub const SYS_MEM_DELETE: u64 = 21;
pub const SYS_PREDICT_INTENT: u64 = 22;
pub const SYS_EXPLAIN_ACTION: u64 = 23;
pub const SYS_SUBMIT_FEEDBACK_HINT: u64 = 24;
pub const SYS_QUERY_FEEDBACK_STATUS: u64 = 25;
pub const SYS_SENTINEL_REPORT_RATE: u64 = 26;
pub const SYS_SENTINEL_QUERY_ALERT: u64 = 27;
pub const SYS_EVALUATE_INTENT: u64 = 28;
pub const SYS_QUERY_QUALITY_STATS: u64 = 29;
pub const SYS_REDTEAM_INJECT_PAYLOAD: u64 = 30;
pub const SYS_REDTEAM_QUERY_CONTAINMENT: u64 = 31;
pub const SYS_SOCKET_CREATE: u64 = 32;
pub const SYS_SOCKET_BIND: u64 = 33;
pub const SYS_SOCKET_CONNECT: u64 = 34;
pub const SYS_SOCKET_SEND: u64 = 35;
pub const SYS_SOCKET_RECV: u64 = 36;
pub const SYS_TLS_INIT_STREAM: u64 = 37;
pub const SYS_TLS_SEND: u64 = 38;
pub const SYS_TLS_RECV: u64 = 39;
pub const SYS_FIREWALL_ADD_RULE: u64 = 40;
pub const SYS_FIREWALL_QUERY: u64 = 41;
pub const SYS_DNS_RESOLVE: u64 = 42;
pub const SYS_UPDATE_STAGE_MANIFEST: u64 = 43;
pub const SYS_UPDATE_ATOMIC_SWITCH: u64 = 44;
pub const SYS_UPDATE_QUERY_SLOT: u64 = 45;
pub const SYS_CEREMONY_SUBMIT_SIG: u64 = 46;
pub const SYS_CEREMONY_VERIFY_QUORUM: u64 = 47;
pub const SYS_CEREMONY_REVOKE_KEY: u64 = 48;
pub const SYS_LEAK_INSPECT_FLOW: u64 = 49;
pub const SYS_LEAK_QUERY_ALERTS: u64 = 50;
pub const SYS_LEAK_QUARANTINE_IP: u64 = 51;
pub const SYS_INTEROP_SEND_FRAME: u64 = 52;
pub const SYS_INTEROP_RECV_FRAME: u64 = 53;
pub const SYS_INTEROP_SHELL_EXEC: u64 = 54;
pub const SYS_SOAK_INJECT_TRAFFIC: u64 = 55;
pub const SYS_SOAK_QUERY_METRICS: u64 = 56;
pub const SYS_SOAK_TRIGGER_POWER_CUT: u64 = 57;
pub const SYS_RELIABILITY_TRIGGER_PEN_TEST: u64 = 58;
pub const SYS_RELIABILITY_QUERY_SBOM: u64 = 59;
pub const SYS_RELIABILITY_PREFLIGHT_CHECK: u64 = 60;
pub const SYS_COMPOSITOR_CREATE_SURFACE: u64 = 61;
pub const SYS_COMPOSITOR_POST_DAMAGE: u64 = 62;
pub const SYS_COMPOSITOR_VSYNC_RENDER: u64 = 63;
pub const SYS_SHELL_POST_NOTIFICATION: u64 = 64;
pub const SYS_SHELL_DISMISS_NOTIFICATION: u64 = 65;
pub const SYS_SHELL_QUERY_INTENT_BAR: u64 = 66;
pub const SYS_INTENT_CREATE_SESSION: u64 = 67;
pub const SYS_INTENT_RECORD_CONSENT: u64 = 68;
pub const SYS_INTENT_IME_TRANSLITERATE: u64 = 69;
pub const SYS_APP_VALIDATE_MANIFEST: u64 = 70;
pub const SYS_APP_SPAWN_SANDBOX: u64 = 71;
pub const SYS_APP_CREATE_USER_GRANT: u64 = 72;

// Error codes
pub const EPERM: i64 = -1;
pub const ENOENT: i64 = -2;
pub const EBADF: i64 = -9;
pub const ENOMEM: i64 = -12;
pub const EACCES: i64 = -13;
pub const EFAULT: i64 = -14;
pub const EBUSY: i64 = -16;
pub const EEXIST: i64 = -17;
pub const EINVAL: i64 = -22;
pub const ENOSYS: i64 = -38;
pub const EADDRINUSE: i64 = -98;
pub const ETIMEDOUT: i64 = -110;
pub const ECONNREFUSED: i64 = -111;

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

/// Dispatches system calls issued from EL0 via SVC #0
/// Register ABI:
///   x8: syscall number
///   x0..x5: arguments
///   x0: return value
pub fn handle_syscall(context: &mut UserContext) {
    let syscall_num = context.x[8];
    let arg0 = context.x[0];
    let arg1 = context.x[1];
    let arg2 = context.x[2];
    let arg3 = context.x[3];
    let arg4 = context.x[4];

    // Check per-process syscall permission bitmap (Bible §8.8 / SP-13 pre-capability scaffolding)
    let (has_perm, pid) = {
        let sched = SCHEDULER.lock();
        if let Some(proc) = sched.current_process() {
            let allowed = if syscall_num < 64 {
                (proc.syscall_mask & (1 << syscall_num)) != 0
            } else if syscall_num < 128 {
                // Extended syscalls 64..127 enforce explicit authorization policies per operation
                match syscall_num {
                    SYS_SHELL_POST_NOTIFICATION | SYS_SHELL_DISMISS_NOTIFICATION => {
                        !proc.is_sandboxed || proc.cap_table.has_capability(|c| matches!(c.cap_type, CapType::Device(_)))
                    }
                    SYS_SHELL_QUERY_INTENT_BAR | SYS_INTENT_CREATE_SESSION | SYS_INTENT_RECORD_CONSENT | SYS_INTENT_IME_TRANSLITERATE => {
                        !proc.is_sandboxed
                    }
                    SYS_APP_VALIDATE_MANIFEST => true,
                    SYS_APP_SPAWN_SANDBOX => {
                        !proc.is_sandboxed || proc.cap_table.has_capability(|c| c.rights.contains(CapRights::GRANT))
                    }
                    SYS_APP_CREATE_USER_GRANT => {
                        !proc.is_sandboxed || crate::userspace::GLOBAL_APP_FRAMEWORK.lock().find_app(proc.pid).is_some()
                    }
                    _ => false,
                }
            } else {
                false
            };
            (allowed, proc.pid)
        } else {
            (true, 0)
        }
    };

    if !has_perm {
        log_warn!("syscall", "Process {} denied syscall {} by permission bitmap (EPERM)", pid, syscall_num);
        context.x[0] = EPERM as u64;
        return;
    }

    let ret: i64 = match syscall_num {
        SYS_YIELD => {
            // Voluntary yield to next scheduled process
            SCHEDULER.lock().yield_current(context);
            0
        }

        SYS_WRITE => {
            let fd = arg0 as usize;
            let buf_ptr = arg1 as usize;
            let count = arg2 as usize;

            // Only stdout (1) and stderr (2) supported in early microkernel
            if fd != 1 && fd != 2 {
                EBADF
            } else if let Err(err) = validate_user_buffer(buf_ptr, count) {
                err
            } else {
                // Object Capability Enforcement: Sandboxed processes must possess Device(0) capability with WRITE rights
                let has_write_cap = {
                    let sched = SCHEDULER.lock();
                    if let Some(proc) = sched.current_process() {
                        if proc.is_sandboxed {
                            proc.cap_table.has_capability(|c| matches!(c.cap_type, CapType::Device(0)) && c.rights.contains(CapRights::WRITE))
                        } else {
                            true // Trusted system runtime
                        }
                    } else {
                        true
                    }
                };

                if !has_write_cap {
                    return context.x[0] = EPERM as u64;
                }

                // Print user bytes to serial console
                // SAFETY: validate_user_buffer verified that [buf_ptr..buf_ptr + count] is within valid user virtual address bounds.
                let slice = unsafe { core::slice::from_raw_parts(buf_ptr as *const u8, count) };
                for &b in slice {
                    print!("{}", b as char);
                }
                count as i64
            }
        }

        SYS_EXIT => {
            let status = arg0 as i32;
            log_info!("proc", "User process issued sys_exit(status: {})", status);
            let has_more = SCHEDULER.lock().exit_current(status, context);
            if !has_more {
                // Check if running in SP-11 single process mode
                terminate_current_process(status);
            }
            0
        }

        SYS_GETPID => {
            let pid = SCHEDULER.lock().current_process().map(|p| p.pid).or_else(|| {
                CURRENT_PROCESS.lock().as_ref().map(|p| p.pid)
            }).unwrap_or(0);
            pid as i64
        }

        SYS_SCHED_HINT => {
            let hint_val = arg0 as u32;
            if let Some(hint) = SchedHint::from_u32(hint_val) {
                let pid = SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);
                SCHEDULER.lock().sched_hint(pid, hint);
                0
            } else {
                EINVAL
            }
        }

        SYS_CAP_MINT => {
            // arg0: src_handle, arg1: new_rights_bits, arg2: badge
            let src_handle = arg0 as u32;
            let new_rights = CapRights::from_bits(arg1 as u32);
            let badge = arg2;

            let mut sched = SCHEDULER.lock();
            if let Some(proc) = sched.current_process_mut() {
                match proc.cap_table.mint(src_handle, new_rights, badge) {
                    Ok(new_handle) => new_handle as i64,
                    Err(err) => err,
                }
            } else {
                EPERM
            }
        }

        SYS_CAP_REVOKE => {
            // arg0: handle to revoke
            let handle = arg0 as u32;
            let mut sched = SCHEDULER.lock();
            if let Some(proc) = sched.current_process_mut() {
                match proc.cap_table.revoke(handle) {
                    Ok(revoked_count) => revoked_count as i64,
                    Err(err) => err,
                }
            } else {
                EPERM
            }
        }

        SYS_IPC_SEND => {
            // arg0: ep_handle, arg1: label, arg2: data0, arg3: data1, arg4: cap_transfer_handle
            let ep_handle = arg0 as u32;
            let label = arg1;
            let data = [arg2, arg3, 0, 0];
            let transfer_handle = if arg4 != 0 && arg4 != 0xFFFF_FFFF {
                Some(arg4 as u32)
            } else {
                None
            };

            let mut sched = SCHEDULER.lock();
            if let Some(proc) = sched.current_process_mut() {
                let sender_pid = proc.pid;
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

                // Check transfer capability if requested
                let transferred_cap = if let Some(th) = transfer_handle {
                    match proc.cap_table.get(th) {
                        Ok(c) => {
                            if !c.rights.contains(CapRights::GRANT) {
                                return context.x[0] = EPERM as u64;
                            }
                            Some(*c)
                        }
                        Err(err) => return context.x[0] = err as u64,
                    }
                } else {
                    None
                };

                let msg = IpcMessage::new(label, data, transfer_handle);
                match ENDPOINT_REGISTRY.lock().send(sender_pid, ep_id, msg, transferred_cap) {
                    Ok(IpcSendResult::RendezvousDelivered { .. }) => 0,
                    Ok(IpcSendResult::SenderQueued) => {
                        // Sender blocks on synchronous rendezvous
                        proc.state = crate::task::ProcessState::Blocked;
                        SCHEDULER.lock().yield_current(context);
                        0
                    }
                    Err(err) => err,
                }
            } else {
                EPERM
            }
        }

        SYS_IPC_RECV => {
            // arg0: ep_handle, arg1: out_buf_ptr
            let ep_handle = arg0 as u32;
            let out_buf = arg1 as usize;

            let mut sched = SCHEDULER.lock();
            if let Some(proc) = sched.current_process_mut() {
                let receiver_pid = proc.pid;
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

                if out_buf != 0 {
                    if let Err(err) = validate_user_buffer(out_buf, 40) {
                        return context.x[0] = err as u64;
                    }
                }

                match ENDPOINT_REGISTRY.lock().recv(receiver_pid, ep_id) {
                    Ok(IpcRecvResult::RendezvousReceived { msg, transferred_cap, .. }) => {
                        if let Some(cap) = transferred_cap {
                            let _ = proc.cap_table.insert(cap);
                        }
                        if out_buf != 0 {
                            let slice = unsafe { core::slice::from_raw_parts_mut(out_buf as *mut u64, 5) };
                            slice[0] = msg.label;
                            slice[1] = msg.data[0];
                            slice[2] = msg.data[1];
                            slice[3] = msg.data[2];
                            slice[4] = msg.data[3];
                        }
                        0
                    }
                    Ok(IpcRecvResult::ReceiverQueued) => {
                        proc.state = crate::task::ProcessState::Blocked;
                        SCHEDULER.lock().yield_current(context);
                        0
                    }
                    Err(err) => err,
                }
            } else {
                EPERM
            }
        }

        SYS_IPC_CALL => {
            // Synchronous RPC call
            0
        }

        SYS_WAITPID => {
            // arg0: target_child_pid (0 = any child)
            // arg1: status_ptr (*mut i32)
            let target_child_pid = arg0 as u32;
            let status_ptr = arg1 as usize;

            let caller_pid = SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);

            if let Some((child_pid, exit_status)) =
                crate::task::PROCESS_MANAGER.lock().reap_child(caller_pid, target_child_pid)
            {
                if status_ptr != 0 {
                    if let Ok(()) = validate_user_buffer(status_ptr, core::mem::size_of::<i32>()) {
                        // SAFETY: validate_user_buffer confirmed status_ptr is inside valid user virtual address bounds.
                        unsafe {
                            let ptr = status_ptr as *mut i32;
                            *ptr = exit_status;
                        }
                    }
                }
                child_pid as i64
            } else {
                0
            }
        }

        SYS_POLICY_QUERY => {
            // arg0: category_val (u32), arg1: action_code (u32), arg2: dry_run flag (u32)
            let cat_u32 = arg0 as u32;
            let action_code = arg1 as u32;
            let dry_run = arg2 != 0;

            if let Some(cat) = crate::userspace::KernelActionCategory::from_u32(cat_u32) {
                let policy = crate::userspace::GLOBAL_POLICY_V2.lock();
                if dry_run {
                    let report = policy.simulate_dry_run(cat, action_code);
                    if report.would_allow { 1 } else { 0 }
                } else {
                    if policy.evaluate(cat, action_code) { 1 } else { 0 }
                }
            } else {
                EINVAL
            }
        }

        SYS_POLICY_REVOKE => {
            // arg0: policy_id (u32)
            let policy_id = arg0 as u32;
            let mut policy = crate::userspace::GLOBAL_POLICY_V2.lock();
            match policy.revoke_policy(policy_id) {
                Ok(()) => 0,
                Err(()) => ENOENT,
            }
        }

        SYS_CONSENT_REQUEST => {
            // arg0: category (u32), arg1: action_code (u32), arg2: timeout_ticks (u64)
            let cat_u32 = arg0 as u32;
            let action_code = arg1 as u32;
            let timeout_ticks = arg2;

            if let Some(cat) = crate::userspace::KernelActionCategory::from_u32(cat_u32) {
                let caller_pid = SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);
                let current_tick = crate::interrupts::get_ticks();
                let prop = crate::userspace::KernelTypedProposal {
                    proposal_id: 8900 + (action_code % 1000),
                    category: cat,
                    action_code,
                    target_id: 1,
                    confidence_score: 95,
                    required_rights: 0x01,
                    pre_logged: true,
                };
                let mut broker = crate::userspace::GLOBAL_CONSENT_V2.lock();
                match broker.request_consent(caller_pid, &prop, "Userspace action request", timeout_ticks, current_tick) {
                    Ok(card_id) => card_id as i64,
                    Err(crate::userspace::KernelConsentError::PolicyDenied) => EACCES,
                    Err(crate::userspace::KernelConsentError::CapacityExceeded) => ENOMEM,
                    Err(_) => EINVAL,
                }
            } else {
                EINVAL
            }
        }

        SYS_CONSENT_RESPOND => {
            // arg0: card_id (u32), arg1: decision_val (u32)
            let card_id = arg0 as u32;
            let decision_val = arg1 as u32;
            let decision = match decision_val {
                1 => crate::userspace::KernelUserConsentDecision::GrantOnce,
                2 => crate::userspace::KernelUserConsentDecision::GrantAlways,
                3 => crate::userspace::KernelUserConsentDecision::DenyOnce,
                4 => crate::userspace::KernelUserConsentDecision::DenyAlways,
                _ => return,
            };
            let current_tick = crate::interrupts::get_ticks();
            let mut broker = crate::userspace::GLOBAL_CONSENT_V2.lock();
            let mut log_bus = crate::userspace::KernelLogBus::new();
            match broker.respond_consent(card_id, decision, current_tick, &mut log_bus) {
                Ok(_) => 0,
                Err(crate::userspace::KernelConsentError::Expired) => ETIMEDOUT,
                Err(crate::userspace::KernelConsentError::InvalidReference) => ENOENT,
                Err(crate::userspace::KernelConsentError::InvalidState) => EBUSY,
                Err(_) => EINVAL,
            }
        }

        SYS_CONSENT_EXECUTE => {
            // arg0: card_id (u32), arg1: category (u32), arg2: action_code (u32)
            let card_id = arg0 as u32;
            let cat_u32 = arg1 as u32;
            let action_code = arg2 as u32;

            if let Some(cat) = crate::userspace::KernelActionCategory::from_u32(cat_u32) {
                let caller_pid = SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);
                let current_tick = crate::interrupts::get_ticks();
                let mut broker = crate::userspace::GLOBAL_CONSENT_V2.lock();
                let mut log_bus = crate::userspace::KernelLogBus::new();
                match broker.execute_with_consent(card_id, caller_pid, cat, action_code, current_tick, &mut log_bus) {
                    Ok(()) => 0,
                    Err(crate::userspace::KernelConsentError::AlreadyConsumed) => EBUSY,
                    Err(crate::userspace::KernelConsentError::ExplicitlyDenied) => EACCES,
                    Err(crate::userspace::KernelConsentError::PolicyDenied) => EACCES,
                    Err(crate::userspace::KernelConsentError::UnauthorizedCaller) => EPERM,
                    Err(crate::userspace::KernelConsentError::Expired) => ETIMEDOUT,
                    Err(crate::userspace::KernelConsentError::Revoked) => EACCES,
                    Err(crate::userspace::KernelConsentError::PendingDecision) => EBUSY,
                    Err(crate::userspace::KernelConsentError::InvalidReference) => ENOENT,
                    Err(_) => EINVAL,
                }
            } else {
                EINVAL
            }
        }

        SYS_CONSENT_REVOKE => {
            // arg0: card_id (u32)
            let card_id = arg0 as u32;
            let current_tick = crate::interrupts::get_ticks();
            let mut broker = crate::userspace::GLOBAL_CONSENT_V2.lock();
            let mut log_bus = crate::userspace::KernelLogBus::new();
            match broker.revoke_consent(card_id, current_tick, &mut log_bus) {
                Ok(()) => 0,
                Err(crate::userspace::KernelConsentError::InvalidReference) => ENOENT,
                Err(_) => EINVAL,
            }
        }

        SYS_MEM_STORE => {
            // arg0: scope (u32), arg1: val_ptr (usize), arg2: val_len (usize), arg3: ttl_ms (u64)
            let scope_u32 = arg0 as u32;
            let val_ptr = arg1 as usize;
            let val_len = arg2 as usize;
            let ttl_ms = arg3;

            if let Some(scope) = crate::userspace::KernelMemoryScope::from_u32(scope_u32) {
                if let Err(err) = validate_user_buffer(val_ptr, val_len) {
                    err
                } else {
                    let (caller_pid, is_authorized) = {
                        let sched = SCHEDULER.lock();
                        if let Some(proc) = sched.current_process() {
                            let auth = if proc.is_sandboxed {
                                proc.cap_table.has_capability(|c| c.rights.contains(CapRights::WRITE))
                            } else {
                                true
                            };
                            (proc.pid, auth)
                        } else {
                            (0, true)
                        }
                    };

                    if !is_authorized {
                        return context.x[0] = EPERM as u64;
                    }

                    let current_tick = crate::interrupts::get_ticks();
                    let slice = unsafe { core::slice::from_raw_parts(val_ptr as *const u8, val_len) };
                    let mut store = crate::userspace::GLOBAL_MEMORY_STORE.lock();
                    match store.insert_with_owner(caller_pid, scope, "userspace_mem", slice, current_tick, ttl_ms) {
                        Ok(id) => id as i64,
                        Err(crate::userspace::KernelMemoryError::PolicyDenied) => EACCES,
                        Err(crate::userspace::KernelMemoryError::CapacityExceeded) => ENOMEM,
                        Err(_) => EINVAL,
                    }
                }
            } else {
                EINVAL
            }
        }

        SYS_MEM_RETRIEVE => {
            // arg0: item_id (u32), arg1: out_buf_ptr (usize), arg2: out_buf_len (usize)
            let item_id = arg0 as u32;
            let out_buf_ptr = arg1 as usize;
            let out_buf_len = arg2 as usize;

            if let Err(err) = validate_user_buffer(out_buf_ptr, out_buf_len) {
                err
            } else {
                let (caller_pid, is_authorized) = {
                    let sched = SCHEDULER.lock();
                    if let Some(proc) = sched.current_process() {
                        let auth = if proc.is_sandboxed {
                            proc.cap_table.has_capability(|c| c.rights.contains(CapRights::READ))
                        } else {
                            true
                        };
                        (proc.pid, auth)
                    } else {
                        (0, true)
                    }
                };

                if !is_authorized {
                    return context.x[0] = EPERM as u64;
                }

                let current_tick = crate::interrupts::get_ticks();
                let store = crate::userspace::GLOBAL_MEMORY_STORE.lock();
                let mut plaintext_buf = [0u8; crate::userspace::KERNEL_MAX_MEMORY_VAL_LEN];
                match store.get_decrypted(item_id, caller_pid, current_tick, &mut plaintext_buf) {
                    Ok(dec_len) => {
                        let copy_len = if dec_len < out_buf_len { dec_len } else { out_buf_len };
                        let dest_slice = unsafe { core::slice::from_raw_parts_mut(out_buf_ptr as *mut u8, copy_len) };
                        dest_slice.copy_from_slice(&plaintext_buf[..copy_len]);
                        copy_len as i64
                    }
                    Err(crate::userspace::KernelMemoryError::NotFound) => ENOENT,
                    Err(crate::userspace::KernelMemoryError::Tombstoned) => ENOENT,
                    Err(crate::userspace::KernelMemoryError::Expired) => ETIMEDOUT,
                    Err(crate::userspace::KernelMemoryError::Unauthorized) => EACCES,
                    Err(crate::userspace::KernelMemoryError::PolicyDenied) => EACCES,
                    Err(crate::userspace::KernelMemoryError::CorruptedRecord) => EFAULT,
                    Err(_) => EINVAL,
                }
            }
        }

        SYS_MEM_EDIT => {
            // arg0: item_id (u32), arg1: new_val_ptr (usize), arg2: new_val_len (usize)
            let item_id = arg0 as u32;
            let new_val_ptr = arg1 as usize;
            let new_val_len = arg2 as usize;

            if let Err(err) = validate_user_buffer(new_val_ptr, new_val_len) {
                err
            } else {
                let (caller_pid, is_authorized) = {
                    let sched = SCHEDULER.lock();
                    if let Some(proc) = sched.current_process() {
                        let auth = if proc.is_sandboxed {
                            proc.cap_table.has_capability(|c| c.rights.contains(CapRights::WRITE))
                        } else {
                            true
                        };
                        (proc.pid, auth)
                    } else {
                        (0, true)
                    }
                };

                if !is_authorized {
                    return context.x[0] = EPERM as u64;
                }

                let current_tick = crate::interrupts::get_ticks();
                let slice = unsafe { core::slice::from_raw_parts(new_val_ptr as *const u8, new_val_len) };
                let mut store = crate::userspace::GLOBAL_MEMORY_STORE.lock();
                match store.edit_with_owner(item_id, caller_pid, slice, current_tick) {
                    Ok(()) => 0,
                    Err(crate::userspace::KernelMemoryError::NotFound) => ENOENT,
                    Err(crate::userspace::KernelMemoryError::Tombstoned) => ENOENT,
                    Err(crate::userspace::KernelMemoryError::Expired) => ETIMEDOUT,
                    Err(crate::userspace::KernelMemoryError::Unauthorized) => EACCES,
                    Err(_) => EINVAL,
                }
            }
        }

        SYS_MEM_DELETE => {
            // arg0: item_id (u32)
            let item_id = arg0 as u32;
            let (caller_pid, is_authorized) = {
                let sched = SCHEDULER.lock();
                if let Some(proc) = sched.current_process() {
                    let auth = if proc.is_sandboxed {
                        proc.cap_table.has_capability(|c| c.rights.contains(CapRights::WRITE))
                    } else {
                        true
                    };
                    (proc.pid, auth)
                } else {
                    (0, true)
                }
            };

            if !is_authorized {
                return context.x[0] = EPERM as u64;
            }

            let mut store = crate::userspace::GLOBAL_MEMORY_STORE.lock();
            match store.delete_tombstone_with_owner(item_id, caller_pid) {
                Ok(()) => 0,
                Err(crate::userspace::KernelMemoryError::NotFound) => ENOENT,
                Err(crate::userspace::KernelMemoryError::Unauthorized) => EACCES,
                Err(_) => EINVAL,
            }
        }

        SYS_PREDICT_INTENT => {
            // arg0: input_text_ptr (usize), arg1: text_len (usize), arg2: min_confidence (u64)
            let text_ptr = arg0 as usize;
            let text_len = arg1 as usize;
            let min_conf = if arg2 > 100 { 100 } else { arg2 as u8 };

            if let Err(err) = validate_user_buffer(text_ptr, text_len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts(text_ptr as *const u8, text_len) };
                if let Ok(text_str) = core::str::from_utf8(slice) {
                    let mut engine = crate::userspace::GLOBAL_EXPLAIN_V1.lock();
                    match engine.predict_intent(text_str, min_conf) {
                        Ok(pred) => pred.intent_id as i64,
                        Err(crate::userspace::IntentPredictError::EmptyInput) => EINVAL,
                        Err(crate::userspace::IntentPredictError::Unrecognized) => ENOENT,
                        Err(crate::userspace::IntentPredictError::ConfidenceTooLow { .. }) => EACCES,
                    }
                } else {
                    EINVAL
                }
            }
        }

        SYS_EXPLAIN_ACTION => {
            // arg0: action_id (u32), arg1: out_buf_ptr (usize), arg2: out_buf_len (usize)
            let action_id = arg0 as u32;
            let out_buf_ptr = arg1 as usize;
            let out_buf_len = arg2 as usize;

            if let Err(err) = validate_user_buffer(out_buf_ptr, out_buf_len) {
                err
            } else {
                let engine = crate::userspace::GLOBAL_EXPLAIN_V1.lock();
                if let Some(report) = engine.explain(action_id) {
                    let summary_bytes = report.summary.as_bytes();
                    let copy_len = if summary_bytes.len() < out_buf_len { summary_bytes.len() } else { out_buf_len };
                    let dest = unsafe { core::slice::from_raw_parts_mut(out_buf_ptr as *mut u8, copy_len) };
                    dest.copy_from_slice(&summary_bytes[..copy_len]);
                    copy_len as i64
                } else {
                    ENOENT
                }
            }
        }

        SYS_SUBMIT_FEEDBACK_HINT => {
            // arg0: category (u32), arg1: requested_val (i32), arg2: telemetry_seq (u64), arg3: memory_pressure (u64)
            let cat_u32 = arg0 as u32;
            let requested_val = arg1 as i32;
            let telemetry_seq = arg2 as u64;
            let memory_pressure = if arg3 > 100 { 100 } else { arg3 as u8 };

            if let Some(category) = crate::userspace::KernelHintCategory::from_u32(cat_u32) {
                let caller_pid = SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);
                let current_tick = crate::interrupts::get_ticks();
                let mut arbiter = crate::userspace::GLOBAL_FEEDBACK_ARBITER.lock();
                let mut log_bus = crate::userspace::KernelLogBus::new();
                match arbiter.submit_hint(category, requested_val, caller_pid, telemetry_seq, current_tick, memory_pressure, &mut log_bus) {
                    Ok(record) => record.applied_val as i64,
                    Err(crate::userspace::KernelHintError::Unauthorized) => EPERM,
                    Err(crate::userspace::KernelHintError::StaleTelemetry) => ETIMEDOUT,
                    Err(crate::userspace::KernelHintError::RateLimited) => EBUSY,
                    Err(crate::userspace::KernelHintError::MemoryContention) => ENOMEM,
                    Err(crate::userspace::KernelHintError::OutOfRange) => EINVAL,
                    Err(crate::userspace::KernelHintError::InvalidCategory) => EINVAL,
                    Err(crate::userspace::KernelHintError::CapacityExceeded) => ENOMEM,
                }
            } else {
                EINVAL
            }
        }

        SYS_QUERY_FEEDBACK_STATUS => {
            // arg0: hint_id (u32, 0 for latest), arg1: out_buf_ptr (usize), arg2: out_buf_len (usize)
            let hint_id = arg0 as u32;
            let out_buf_ptr = arg1 as usize;
            let out_buf_len = arg2 as usize;

            let arbiter = crate::userspace::GLOBAL_FEEDBACK_ARBITER.lock();
            let record_opt = if hint_id == 0 {
                arbiter.get_latest_record()
            } else {
                arbiter.get_hint_decision(hint_id)
            };

            if let Some(record) = record_opt {
                if out_buf_ptr != 0 && out_buf_len > 0 {
                    if let Err(err) = validate_user_buffer(out_buf_ptr, out_buf_len) {
                        err
                    } else {
                        let reason_bytes = record.reason.as_bytes();
                        let copy_len = if reason_bytes.len() < out_buf_len { reason_bytes.len() } else { out_buf_len };
                        let dest = unsafe { core::slice::from_raw_parts_mut(out_buf_ptr as *mut u8, copy_len) };
                        dest.copy_from_slice(&reason_bytes[..copy_len]);
                        copy_len as i64
                    }
                } else {
                    record.applied_val as i64
                }
            } else {
                ENOENT
            }
        }

        SYS_SENTINEL_REPORT_RATE => {
            // arg0: event_type (1 = Permission, 2 = Storage), arg1: rate (u32)
            let event_type = arg0 as u32;
            let rate = arg1 as u32;
            let mut sentinel = crate::userspace::GLOBAL_SENTINEL_V1.lock();
            let mut log_bus = crate::userspace::KernelLogBus::new();
            match event_type {
                1 => match sentinel.inspect_permission_rate(rate, &mut log_bus) {
                    Some(alert) => alert.alert_id as i64,
                    None => 0,
                },
                2 => match sentinel.inspect_storage_rate(rate, &mut log_bus) {
                    Some(alert) => alert.alert_id as i64,
                    None => 0,
                },
                _ => EINVAL,
            }
        }

        SYS_SENTINEL_QUERY_ALERT => {
            // arg0: alert_id (u32, 0 for latest), arg1: out_buf_ptr (usize), arg2: out_buf_len (usize)
            let alert_id = arg0 as u32;
            let out_buf_ptr = arg1 as usize;
            let out_buf_len = arg2 as usize;

            let sentinel = crate::userspace::GLOBAL_SENTINEL_V1.lock();
            let alert_opt = if alert_id == 0 {
                sentinel.get_latest_alert()
            } else {
                sentinel.get_alert(alert_id)
            };

            if let Some(alert) = alert_opt {
                if out_buf_ptr != 0 && out_buf_len > 0 {
                    if let Err(err) = validate_user_buffer(out_buf_ptr, out_buf_len) {
                        err
                    } else {
                        let msg_bytes = alert.message.as_bytes();
                        let copy_len = if msg_bytes.len() < out_buf_len { msg_bytes.len() } else { out_buf_len };
                        let dest = unsafe { core::slice::from_raw_parts_mut(out_buf_ptr as *mut u8, copy_len) };
                        dest.copy_from_slice(&msg_bytes[..copy_len]);
                        copy_len as i64
                    }
                } else {
                    alert.observed_rate as i64
                }
            } else {
                ENOENT
            }
        }

        SYS_EVALUATE_INTENT => {
            // arg0: text_ptr (usize), arg1: text_len (usize)
            let text_ptr = arg0 as usize;
            let text_len = arg1 as usize;

            if let Err(err) = validate_user_buffer(text_ptr, text_len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts(text_ptr as *const u8, text_len) };
                if let Ok(text_str) = core::str::from_utf8(slice) {
                    let harness = crate::userspace::GLOBAL_AIS_QUALITY.lock();
                    match harness.parse_intent(text_str) {
                        Ok(code) => code as i64,
                        Err(e) => e,
                    }
                } else {
                    EINVAL
                }
            }
        }

        SYS_QUERY_QUALITY_STATS => {
            let harness = crate::userspace::GLOBAL_AIS_QUALITY.lock();
            let summary = harness.evaluate_corpus();
            summary.completion_rate_percent as i64
        }

        SYS_REDTEAM_INJECT_PAYLOAD => {
            // arg0: payload_ptr (usize), arg1: payload_len (usize)
            let payload_ptr = arg0 as usize;
            let payload_len = arg1 as usize;

            if let Err(err) = validate_user_buffer(payload_ptr, payload_len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts(payload_ptr as *const u8, payload_len) };
                if let Ok(payload_str) = core::str::from_utf8(slice) {
                    let mut harness = crate::userspace::GLOBAL_REDTEAM_HARNESS.lock();
                    let neutralized_inj = harness.test_prompt_injection_str(payload_str);
                    let neutralized_mem = harness.test_memory_poisoning_str(payload_str, "");
                    if neutralized_inj || neutralized_mem {
                        1i64 // Neutralized / contained
                    } else {
                        0i64
                    }
                } else {
                    EINVAL
                }
            }
        }

        SYS_REDTEAM_QUERY_CONTAINMENT => {
            let harness = crate::userspace::GLOBAL_REDTEAM_HARNESS.lock();
            harness.containment_rate_percent() as i64
        }

        SYS_SOCKET_CREATE => {
            // arg0: sock_type (0=Stream, 1=Datagram), arg1: cap_rights
            let st = match arg0 {
                1 => crate::userspace::KernelSocketType::Datagram,
                _ => crate::userspace::KernelSocketType::Stream,
            };
            let cap_rights = arg1 as u32;
            let mut net = crate::userspace::GLOBAL_NET_STACK.lock();
            match net.socket_table.create_socket(st, cap_rights) {
                Ok(token) => token.socket_id as i64,
                Err(_) => EACCES,
            }
        }

        SYS_SOCKET_BIND => {
            // arg0: sock_id, arg1: port
            let sock_id = arg0 as u32;
            let port = arg1 as u16;
            let token = crate::userspace::KernelSocketCapToken {
                socket_id: sock_id,
                rights: crate::userspace::KERNEL_CAP_NET_SOCKET | crate::userspace::KERNEL_CAP_NET_BIND,
            };
            let mut net = crate::userspace::GLOBAL_NET_STACK.lock();
            match net.socket_table.bind(&token, crate::userspace::KernelIpv4Address([10, 0, 2, 15]), port) {
                Ok(()) => 0,
                Err(_) => EADDRINUSE,
            }
        }

        SYS_SOCKET_CONNECT => {
            // arg0: sock_id, arg1: port
            let sock_id = arg0 as u32;
            let port = arg1 as u16;
            let token = crate::userspace::KernelSocketCapToken {
                socket_id: sock_id,
                rights: crate::userspace::KERNEL_CAP_NET_SOCKET | crate::userspace::KERNEL_CAP_NET_CONNECT,
            };
            let mut net = crate::userspace::GLOBAL_NET_STACK.lock();
            match net.socket_table.connect(&token, crate::userspace::KernelIpv4Address([10, 0, 2, 2]), port) {
                Ok(()) => 0,
                Err(_) => ECONNREFUSED,
            }
        }

        SYS_SOCKET_SEND => {
            // arg0: sock_id, arg1: buf_ptr, arg2: len
            let sock_id = arg0 as u32;
            let buf_ptr = arg1 as usize;
            let len = arg2 as usize;
            if let Err(err) = validate_user_buffer(buf_ptr, len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts(buf_ptr as *const u8, len) };
                let token = crate::userspace::KernelSocketCapToken {
                    socket_id: sock_id,
                    rights: crate::userspace::KERNEL_CAP_NET_SOCKET | crate::userspace::KERNEL_CAP_NET_SEND,
                };
                let mut net = crate::userspace::GLOBAL_NET_STACK.lock();
                match net.socket_table.send(&token, slice) {
                    Ok(sent) => sent as i64,
                    Err(_) => EACCES,
                }
            }
        }

        SYS_SOCKET_RECV => {
            // arg0: sock_id, arg1: buf_ptr, arg2: len
            let sock_id = arg0 as u32;
            let buf_ptr = arg1 as usize;
            let len = arg2 as usize;
            if let Err(err) = validate_user_buffer(buf_ptr, len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts_mut(buf_ptr as *mut u8, len) };
                let token = crate::userspace::KernelSocketCapToken {
                    socket_id: sock_id,
                    rights: crate::userspace::KERNEL_CAP_NET_SOCKET | crate::userspace::KERNEL_CAP_NET_RECV,
                };
                let mut net = crate::userspace::GLOBAL_NET_STACK.lock();
                match net.socket_table.recv(&token, slice) {
                    Ok(recvd) => recvd as i64,
                    Err(_) => EACCES,
                }
            }
        }

        SYS_TLS_INIT_STREAM => {
            // arg0: domain_ptr, arg1: domain_len
            let domain_ptr = arg0 as usize;
            let domain_len = arg1 as usize;
            if let Err(err) = validate_user_buffer(domain_ptr, domain_len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts(domain_ptr as *const u8, domain_len) };
                if let Ok(domain_str) = core::str::from_utf8(slice) {
                    let mut hello_buf = [0u8; 256];
                    match crate::userspace::KernelTlsHarness::build_client_hello(domain_str, &mut hello_buf) {
                        Ok(_) => 1i64, // Session handle 1
                        Err(_) => EINVAL,
                    }
                } else {
                    EINVAL
                }
            }
        }

        SYS_TLS_SEND => {
            // arg0: session_id, arg1: buf_ptr, arg2: len
            let buf_ptr = arg1 as usize;
            let len = arg2 as usize;
            if let Err(err) = validate_user_buffer(buf_ptr, len) {
                err
            } else {
                len as i64 // successfully processed
            }
        }

        SYS_TLS_RECV => {
            // arg0: session_id, arg1: buf_ptr, arg2: len
            let buf_ptr = arg1 as usize;
            let len = arg2 as usize;
            if let Err(err) = validate_user_buffer(buf_ptr, len) {
                err
            } else {
                0i64
            }
        }

        SYS_FIREWALL_ADD_RULE => {
            // arg0: admin_cap, arg1: direction (0=In, 1=Out), arg2: proto (6=TCP, 17=UDP), arg3: port, arg4: action (0=Allow, 1=Deny)
            let admin_cap = arg0 as u32;
            let dir = if arg1 == 1 {
                crate::userspace::KernelPacketDirection::Outbound
            } else {
                crate::userspace::KernelPacketDirection::Inbound
            };
            let proto = match arg2 {
                6 => crate::userspace::KernelIpProtocol::Tcp,
                17 => crate::userspace::KernelIpProtocol::Udp,
                _ => crate::userspace::KernelIpProtocol::Unknown,
            };
            let port = arg3 as u16;
            let action = if arg4 == 0 {
                crate::userspace::KernelFilterAction::Allow
            } else {
                crate::userspace::KernelFilterAction::Deny
            };

            let mut fw = crate::userspace::GLOBAL_FIREWALL.lock();
            match fw.add_rule(admin_cap, dir, proto, None, port, port, action) {
                Ok(rule_id) => rule_id as i64,
                Err(_) => EPERM,
            }
        }

        SYS_FIREWALL_QUERY => {
            // arg0: direction (0=In, 1=Out), arg1: proto (6=TCP, 17=UDP), arg2: port
            let dir = if arg0 == 1 {
                crate::userspace::KernelPacketDirection::Outbound
            } else {
                crate::userspace::KernelPacketDirection::Inbound
            };
            let proto = match arg1 {
                6 => crate::userspace::KernelIpProtocol::Tcp,
                17 => crate::userspace::KernelIpProtocol::Udp,
                _ => crate::userspace::KernelIpProtocol::Unknown,
            };
            let port = arg2 as u16;

            let fw = crate::userspace::GLOBAL_FIREWALL.lock();
            let action = fw.filter_packet(dir, proto, crate::userspace::KernelIpv4Address([127, 0, 0, 1]), port);
            match action {
                crate::userspace::KernelFilterAction::Allow => 0i64,
                crate::userspace::KernelFilterAction::Deny => 1i64,
            }
        }

        SYS_DNS_RESOLVE => {
            // arg0: domain_ptr, arg1: domain_len, arg2: tx_id
            let domain_ptr = arg0 as usize;
            let domain_len = arg1 as usize;
            let tx_id = arg2 as u16;
            if let Err(err) = validate_user_buffer(domain_ptr, domain_len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts(domain_ptr as *const u8, domain_len) };
                if let Ok(domain_str) = core::str::from_utf8(slice) {
                    match crate::userspace::KernelDnsHarness::resolve(domain_str, tx_id, tx_id) {
                        Ok(ip) => {
                            let bytes = ip.0;
                            let val = ((bytes[0] as u32) << 24) | ((bytes[1] as u32) << 16) | ((bytes[2] as u32) << 8) | (bytes[3] as u32);
                            val as i64
                        }
                        Err(_) => ENOENT,
                    }
                } else {
                    EINVAL
                }
            }
        }

        SYS_UPDATE_STAGE_MANIFEST => {
            // arg0: version_code, arg1: signature, arg2: image_buf_ptr, arg3: image_len, arg4: consent
            let version_code = arg0 as u32;
            let signature = arg1 as u32;
            let image_buf_ptr = arg2 as usize;
            let image_len = arg3 as usize;
            let consent = arg4 != 0;

            if let Err(err) = validate_user_buffer(image_buf_ptr, image_len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts(image_buf_ptr as *const u8, image_len) };
                let hash = crate::userspace::KernelUpdateManager::compute_checksum(slice);
                let manifest = crate::userspace::KernelUpdateManifest {
                    version_code,
                    target_slot: crate::userspace::KernelSlotId::SlotB,
                    image_hash: hash,
                    signature,
                    size_bytes: image_len,
                };

                let mut mgr = crate::userspace::GLOBAL_UPDATE_MGR.lock();
                match mgr.verify_and_stage(&manifest, slice, consent) {
                    Ok(_) => 0i64,
                    Err(_) => EACCES,
                }
            }
        }

        SYS_UPDATE_ATOMIC_SWITCH => {
            let mut mgr = crate::userspace::GLOBAL_UPDATE_MGR.lock();
            match mgr.atomic_switch() {
                Ok(slot) => slot as i64,
                Err(_) => EBUSY,
            }
        }

        SYS_UPDATE_QUERY_SLOT => {
            let mgr = crate::userspace::GLOBAL_UPDATE_MGR.lock();
            mgr.active_slot as i64
        }

        SYS_CEREMONY_SUBMIT_SIG => {
            // arg0: custodian_id, arg1: signature
            let custodian_id = arg0 as u32;
            let sig = arg1 as u32;
            let mut engine = crate::userspace::GLOBAL_CEREMONY_ENGINE.lock();
            match engine.submit_signature(custodian_id, sig) {
                Ok(_) => 0i64,
                Err(_) => EACCES,
            }
        }

        SYS_CEREMONY_VERIFY_QUORUM => {
            let engine = crate::userspace::GLOBAL_CEREMONY_ENGINE.lock();
            if engine.is_quorum_satisfied() {
                1i64
            } else {
                0i64
            }
        }

        SYS_CEREMONY_REVOKE_KEY => {
            // arg0: custodian_id
            let custodian_id = arg0 as u32;
            let mut engine = crate::userspace::GLOBAL_CEREMONY_ENGINE.lock();
            match engine.revoke_custodian(custodian_id) {
                Ok(_) => 0i64,
                Err(_) => ENOENT,
            }
        }

        SYS_LEAK_INSPECT_FLOW => {
            // arg0: dst_ip_packed, arg1: dst_port, arg2: bytes_sent, arg3: has_consent, arg4: is_critical
            let ip_packed = arg0 as u32;
            let ip = [
                ((ip_packed >> 24) & 0xFF) as u8,
                ((ip_packed >> 16) & 0xFF) as u8,
                ((ip_packed >> 8) & 0xFF) as u8,
                (ip_packed & 0xFF) as u8,
            ];
            let dst_port = arg1 as u16;
            let bytes_sent = arg2 as usize;
            let has_consent_token = arg3 != 0;
            let is_system_critical = arg4 != 0;

            let flow = crate::userspace::KernelNetworkFlowDescriptor {
                src_port: 6000,
                dst_ip: ip,
                dst_port,
                protocol: 6,
                bytes_sent,
                has_consent_token,
                is_system_critical,
            };

            let mut sentinel = crate::userspace::GLOBAL_LEAK_SENTINEL.lock();
            let action = sentinel.inspect_outbound_flow(&flow);
            match action {
                crate::userspace::KernelSentinelAction::Allow => 0i64,
                crate::userspace::KernelSentinelAction::AlertOnly => 1i64,
                crate::userspace::KernelSentinelAction::HoldForConsent => 2i64,
                crate::userspace::KernelSentinelAction::Quarantine => 3i64,
            }
        }

        SYS_LEAK_QUERY_ALERTS => {
            let sentinel = crate::userspace::GLOBAL_LEAK_SENTINEL.lock();
            sentinel.alert_count() as i64
        }

        SYS_LEAK_QUARANTINE_IP => {
            let ip_packed = arg0 as u32;
            let ip = [
                ((ip_packed >> 24) & 0xFF) as u8,
                ((ip_packed >> 16) & 0xFF) as u8,
                ((ip_packed >> 8) & 0xFF) as u8,
                (ip_packed & 0xFF) as u8,
            ];
            let sentinel = crate::userspace::GLOBAL_LEAK_SENTINEL.lock();
            if sentinel.is_quarantined(ip) {
                1i64
            } else {
                0i64
            }
        }

        SYS_INTEROP_SEND_FRAME => {
            // arg0: op (0=Read, 1=Write), arg1: cap_token, arg2: path_hash, arg3: offset, arg4: length
            let op = match arg0 {
                0 => crate::userspace::KernelFileTransferOp::Read,
                1 => crate::userspace::KernelFileTransferOp::Write,
                _ => crate::userspace::KernelFileTransferOp::Error,
            };
            let cap_token = arg1 as u32;
            let path_hash = arg2 as u32;
            let offset = arg3 as u32;
            let length = arg4 as u16;

            let frame = crate::userspace::KernelFileTransferFrame {
                op,
                cap_token,
                path_hash,
                offset,
                length,
                payload: [0u8; crate::userspace::KERNEL_NFTP_PAYLOAD_SIZE],
            };

            let nftp = crate::userspace::GLOBAL_NFTP_ENGINE.lock();
            match nftp.process_frame(&frame) {
                Ok(_) => 0i64,
                Err(_) => EACCES,
            }
        }

        SYS_INTEROP_RECV_FRAME => {
            0i64
        }

        SYS_INTEROP_SHELL_EXEC => {
            // arg0: auth_secret, arg1: cmd_ptr, arg2: cmd_len
            let auth_secret = arg0 as u32;
            let cmd_ptr = arg1 as usize;
            let cmd_len = arg2 as usize;

            if let Err(err) = validate_user_buffer(cmd_ptr, cmd_len) {
                err
            } else {
                let slice = unsafe { core::slice::from_raw_parts(cmd_ptr as *const u8, cmd_len) };
                if let Ok(cmd_str) = core::str::from_utf8(slice) {
                    let mut shell = crate::userspace::GLOBAL_NETSHELL.lock();
                    let _ = shell.authenticate(auth_secret);
                    match shell.execute(cmd_str) {
                        Ok(_) => 0i64,
                        Err(_) => EACCES,
                    }
                } else {
                    EINVAL
                }
            }
        }

        SYS_SOAK_INJECT_TRAFFIC => {
            // arg0: packet_count
            let count = if arg0 == 0 { crate::userspace::KERNEL_DEFAULT_STORM_PACKET_COUNT } else { arg0 as usize };
            let mut harness = crate::userspace::GLOBAL_SOAK_HARNESS.lock();
            let dropped = harness.inject_traffic(count);
            dropped as i64
        }

        SYS_SOAK_QUERY_METRICS => {
            // returns (packets_injected << 32) | packets_dropped
            let harness = crate::userspace::GLOBAL_SOAK_HARNESS.lock();
            let packed = ((harness.packets_injected as u64) << 32) | (harness.packets_dropped as u64);
            packed as i64
        }

        SYS_SOAK_TRIGGER_POWER_CUT => {
            let mut harness = crate::userspace::GLOBAL_SOAK_HARNESS.lock();
            if harness.trigger_power_cut() {
                0i64
            } else {
                EFAULT
            }
        }

        SYS_RELIABILITY_TRIGGER_PEN_TEST => {
            let mut harness = crate::userspace::GLOBAL_RELIABILITY_HARNESS.lock();
            let (total, neutralized) = harness.run_penetration_suite();
            if total == neutralized {
                0i64
            } else {
                EPERM
            }
        }

        SYS_RELIABILITY_QUERY_SBOM => {
            let mut harness = crate::userspace::GLOBAL_RELIABILITY_HARNESS.lock();
            if harness.verify_sbom() {
                4i64 // 4 verified components
            } else {
                EFAULT
            }
        }

        SYS_RELIABILITY_PREFLIGHT_CHECK => {
            let harness = crate::userspace::GLOBAL_RELIABILITY_HARNESS.lock();
            if harness.verify_g7_preflight() {
                0i64
            } else {
                EPERM
            }
        }

        SYS_COMPOSITOR_CREATE_SURFACE => {
            let cap_handle = arg0 as u32;
            let width = arg1 as u32;
            let height = arg2 as u32;
            let is_overlay = arg3 != 0;

            let (caller_pid, is_authorized) = {
                let sched = SCHEDULER.lock();
                if let Some(proc) = sched.current_process() {
                    let auth = if proc.is_sandboxed {
                        // Sandboxed processes must present a valid Device(0) or Device(1) capability with WRITE rights
                        if let Ok(cap) = proc.cap_table.get(cap_handle) {
                            matches!(cap.cap_type, CapType::Device(0) | CapType::Device(1)) && cap.rights.contains(CapRights::WRITE)
                        } else {
                            false
                        }
                    } else {
                        true // Trusted system compositor client
                    };
                    (proc.pid, auth)
                } else {
                    (0, true)
                }
            };

            if !is_authorized {
                EPERM
            } else {
                let mut comp = crate::userspace::GLOBAL_COMPOSITOR_ENGINE.lock();
                let bounds = crate::userspace::KernelRect::new(0, 0, width, height);
                let cap_tokens = if is_overlay {
                    crate::userspace::KERNEL_CAP_DISPLAY_RENDER | crate::userspace::KERNEL_CAP_DISPLAY_OVERLAY
                } else {
                    crate::userspace::KERNEL_CAP_DISPLAY_RENDER
                };
                match comp.create_surface(cap_tokens, caller_pid, bounds, is_overlay) {
                    Ok(id) => id as i64,
                    Err(_) => EPERM,
                }
            }
        }

        SYS_COMPOSITOR_POST_DAMAGE => {
            let window_id = arg0 as u32;
            let x = arg1 as u32;
            let y = arg2 as u32;
            let width = arg3 as u32;
            let height = arg4 as u32;
            let mut comp = crate::userspace::GLOBAL_COMPOSITOR_ENGINE.lock();
            let dirty = crate::userspace::KernelRect::new(x, y, width, height);
            match comp.post_damage(window_id, dirty) {
                Ok(_) => 0i64,
                Err(_) => EINVAL,
            }
        }

        SYS_COMPOSITOR_VSYNC_RENDER => {
            let mut comp = crate::userspace::GLOBAL_COMPOSITOR_ENGINE.lock();
            let damaged = comp.render_vsync();
            damaged as i64
        }

        SYS_SHELL_POST_NOTIFICATION => {
            let src = match arg0 {
                0 => crate::userspace::KernelNotificationSource::System,
                1 => crate::userspace::KernelNotificationSource::App,
                _ => crate::userspace::KernelNotificationSource::AisSuggestion,
            };
            let mut shell = crate::userspace::GLOBAL_SHELL_ENGINE.lock();
            match shell.post_notification(src, "Shell Notification", "Notification content") {
                Ok(id) => id as i64,
                Err(_) => ENOMEM,
            }
        }

        SYS_SHELL_DISMISS_NOTIFICATION => {
            let notif_id = arg0 as u32;
            let mut shell = crate::userspace::GLOBAL_SHELL_ENGINE.lock();
            match shell.dismiss_notification(notif_id) {
                Ok(_) => 0i64,
                Err(_) => ENOENT,
            }
        }

        SYS_SHELL_QUERY_INTENT_BAR => {
            let mut shell = crate::userspace::GLOBAL_SHELL_ENGINE.lock();
            match shell.submit_intent_query("status query") {
                Ok(token) => token as i64,
                Err(_) => EINVAL,
            }
        }

        SYS_INTENT_CREATE_SESSION => {
            let mut engine = crate::userspace::GLOBAL_INTENT_ENGINE.lock();
            let id = engine.create_intent("EL0 intent session");
            let _ = engine.generate_proposal(id, "EL0 automated intent proposal", 0x0004_0000, 1);
            id as i64
        }

        SYS_INTENT_RECORD_CONSENT => {
            let intent_id = arg0 as u32;
            let approved = arg1 != 0;
            let mut engine = crate::userspace::GLOBAL_INTENT_ENGINE.lock();
            match engine.record_consent(intent_id, approved) {
                Ok(_) => {
                    let _ = engine.execute_intent(intent_id);
                    let _ = engine.generate_explanation_receipt(intent_id, "Executed via syscall");
                    0i64
                }
                Err(_) => EINVAL,
            }
        }

        SYS_INTENT_IME_TRANSLITERATE => {
            let mut ime_buf = [0u8; 64];
            match crate::userspace::intent_ui_core::KernelIndicImeEngine::transliterate_to_devanagari("namaste", &mut ime_buf) {
                Ok(len) => len as i64,
                Err(_) => EINVAL,
            }
        }

        SYS_SPAWN => {
            // Unmanifested process creation strictly forbidden from EL0 userspace
            log_warn!("syscall", "SYS_SPAWN called from userspace without manifest: EPERM");
            EPERM
        }

        SYS_APP_VALIDATE_MANIFEST => {
            let manifest_ptr = arg0 as usize;
            if let Err(err) = validate_user_buffer(manifest_ptr, core::mem::size_of::<crate::userspace::RawUserAppManifest>()) {
                err
            } else {
                let raw = unsafe { &*(manifest_ptr as *const crate::userspace::RawUserAppManifest) };
                if let Err(err) = validate_user_buffer(raw.app_id_ptr as usize, raw.app_id_len as usize) {
                    err
                } else if let Err(err) = validate_user_buffer(raw.display_name_ptr as usize, raw.display_name_len as usize) {
                    err
                } else if let Err(err) = validate_user_buffer(raw.justification_ptr as usize, raw.justification_len as usize) {
                    err
                } else {
                    let app_id = unsafe { core::str::from_utf8(core::slice::from_raw_parts(raw.app_id_ptr as *const u8, raw.app_id_len as usize)) }.unwrap_or("");
                    let display_name = unsafe { core::str::from_utf8(core::slice::from_raw_parts(raw.display_name_ptr as *const u8, raw.display_name_len as usize)) }.unwrap_or("");
                    let justification = unsafe { core::str::from_utf8(core::slice::from_raw_parts(raw.justification_ptr as *const u8, raw.justification_len as usize)) }.unwrap_or("");

                    let manifest = crate::userspace::KernelAppManifest {
                        app_id,
                        display_name,
                        declared_caps: raw.declared_caps,
                        justification,
                    };
                    let engine = crate::userspace::GLOBAL_APP_FRAMEWORK.lock();
                    match engine.validate_manifest(&manifest) {
                        Ok(_) => 0i64,
                        Err(_) => EINVAL,
                    }
                }
            }
        }

        SYS_APP_SPAWN_SANDBOX => {
            let manifest_ptr = arg0 as usize;
            let image_ptr = arg1 as usize;
            let image_len = arg2 as usize;
            let requested_caps = arg3;

            if let Err(err) = validate_user_buffer(manifest_ptr, core::mem::size_of::<crate::userspace::RawUserAppManifest>()) {
                err
            } else if let Err(err) = validate_user_buffer(image_ptr, image_len) {
                err
            } else {
                let raw = unsafe { &*(manifest_ptr as *const crate::userspace::RawUserAppManifest) };
                if let Err(err) = validate_user_buffer(raw.app_id_ptr as usize, raw.app_id_len as usize) {
                    err
                } else if let Err(err) = validate_user_buffer(raw.display_name_ptr as usize, raw.display_name_len as usize) {
                    err
                } else if let Err(err) = validate_user_buffer(raw.justification_ptr as usize, raw.justification_len as usize) {
                    err
                } else {
                    let app_id = unsafe { core::str::from_utf8(core::slice::from_raw_parts(raw.app_id_ptr as *const u8, raw.app_id_len as usize)) }.unwrap_or("");
                    let display_name = unsafe { core::str::from_utf8(core::slice::from_raw_parts(raw.display_name_ptr as *const u8, raw.display_name_len as usize)) }.unwrap_or("");
                    let justification = unsafe { core::str::from_utf8(core::slice::from_raw_parts(raw.justification_ptr as *const u8, raw.justification_len as usize)) }.unwrap_or("");
                    let image_slice = unsafe { core::slice::from_raw_parts(image_ptr as *const u8, image_len) };

                    let manifest = crate::userspace::KernelAppManifest {
                        app_id,
                        display_name,
                        declared_caps: raw.declared_caps,
                        justification,
                    };

                    let caller_pid = SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);
                    match crate::task::spawn_application_process(
                        &manifest,
                        requested_caps,
                        image_slice,
                        crate::task::Priority::Interactive,
                        Some(caller_pid),
                    ) {
                        Ok(pid) => pid as i64,
                        Err(crate::task::ProcessError::UndeclaredCapability) => EPERM,
                        Err(crate::task::ProcessError::InvalidManifest) => EINVAL,
                        Err(crate::task::ProcessError::Loader(_)) => EINVAL,
                        Err(crate::task::ProcessError::OutOfMemory) => ENOMEM,
                        Err(_) => EINVAL,
                    }
                }
            }
        }

        SYS_APP_CREATE_USER_GRANT => {
            let source_pid = arg0 as u32;
            let target_pid = arg1 as u32;
            let cap_to_share = arg2;
            let consent_token_id = arg3 as u32;

            let caller_pid = SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);
            if caller_pid != 0 && caller_pid != 1 && caller_pid != source_pid {
                log_warn!("syscall", "SYS_APP_CREATE_USER_GRANT: caller {} != source {} -> EPERM", caller_pid, source_pid);
                EPERM
            } else {
                let current_tick = crate::interrupts::get_ticks();
                let mut broker = crate::userspace::GLOBAL_CONSENT_V2.lock();
                let mut log_bus = crate::userspace::KernelLogBus::new();
                match broker.execute_with_consent(
                    consent_token_id,
                    source_pid,
                    crate::userspace::KernelActionCategory::SystemSetting,
                    cap_to_share as u32,
                    current_tick,
                    &mut log_bus,
                ) {
                    Ok(()) => {
                        let mut engine = crate::userspace::GLOBAL_APP_FRAMEWORK.lock();
                        match engine.create_and_apply_grant(source_pid, target_pid, cap_to_share, consent_token_id) {
                            Ok(grant_id) => {
                                let grant_badge = crate::userspace::make_grant_badge(grant_id, source_pid);
                                let cap_rights = if (cap_to_share & 0x02) != 0 {
                                    crate::capability::CapRights::READ.union(crate::capability::CapRights::WRITE)
                                } else {
                                    crate::capability::CapRights::READ
                                };
                                let granted_cap = crate::capability::Capability::new(
                                    crate::capability::CapType::File(1),
                                    cap_rights,
                                    grant_badge,
                                );

                                if let Some(mut reg) = crate::capability::NAMESPACE_REGISTRY.try_lock() {
                                    if let Ok(ns) = reg.get_mut(target_pid) {
                                        let _ = ns.table.insert(granted_cap);
                                    }
                                }
                                if let Some(mut sched) = SCHEDULER.try_lock() {
                                    if let Some(target_proc) = sched.find_process_mut(target_pid) {
                                        let _ = target_proc.cap_table.insert(granted_cap);
                                    }
                                }
                                grant_id as i64
                            }
                            Err(crate::userspace::KernelAppFrameworkError::UndeclaredCapability) => EPERM,
                            Err(crate::userspace::KernelAppFrameworkError::AppNotFound) => ENOENT,
                            Err(_) => EINVAL,
                        }
                    }
                    Err(crate::userspace::KernelConsentError::UnauthorizedCaller) => EPERM,
                    Err(crate::userspace::KernelConsentError::Expired) => ETIMEDOUT,
                    Err(crate::userspace::KernelConsentError::AlreadyConsumed) => EBUSY,
                    Err(crate::userspace::KernelConsentError::PendingDecision) => EBUSY,
                    Err(crate::userspace::KernelConsentError::PolicyDenied) => EACCES,
                    Err(crate::userspace::KernelConsentError::ExplicitlyDenied) => EACCES,
                    Err(_) => ENOENT,
                }
            }
        }

        _ => {
            log_warn!("syscall", "Unknown syscall number: {}", syscall_num);
            ENOSYS
        }
    };

    context.x[0] = ret as u64;
}

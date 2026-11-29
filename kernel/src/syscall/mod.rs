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
pub const SYS_FB_INFO: u64 = 12;
pub const SYS_TOUCH_POLL: u64 = 13;
pub const SYS_SHM_MAP: u64 = 14;
pub const SYS_TIME_GET: u64 = 15;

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
    crate::sync::Spinlock::new(crate::driver_framework::InputDriver::new(1, 0));

/// Enqueues a raw input event into the bounded kernel ring buffer for `SYS_TOUCH_POLL`.
pub fn push_ux_input_event(
    event_type: crate::driver_framework::InputEventType,
    code: u16,
    value: i32,
    buttons: u8,
) -> bool {
    let mut q = UX_INPUT_QUEUE.lock();
    q.is_ready = true;
    if q.count >= crate::driver_framework::reference::input::MAX_INPUT_EVENTS {
        return false;
    }
    let idx = q.head;
    q.events[idx] = crate::driver_framework::InputEvent {
        event_type,
        code,
        value,
        buttons,
    };
    q.head = (q.head + 1) % crate::driver_framework::reference::input::MAX_INPUT_EVENTS;
    q.count += 1;
    q.total_events += 1;
    true
}

fn check_range_in_aspace(
    space: &crate::mm::address_space::AddressSpace,
    out_ptr: usize,
    size: usize,
    require_write: bool,
) -> i64 {
    let start_page = out_ptr & !(crate::mm::page_table::PAGE_SIZE_4K - 1);
    let end_page = (out_ptr + size - 1) & !(crate::mm::page_table::PAGE_SIZE_4K - 1);
    let mut page = start_page;
    while page <= end_page {
        match space.translate(page) {
            Some((_, flags)) => {
                if !flags.is_user() {
                    return EFAULT;
                }
                if require_write && (!flags.is_writable() || flags.is_cow()) {
                    return EFAULT;
                }
            }
            None => return EFAULT,
        }
        page = page.saturating_add(crate::mm::page_table::PAGE_SIZE_4K);
    }
    0
}

fn check_mapped_user_range_with_perm(out_ptr: usize, size: usize, require_write: bool) -> i64 {
    if let Err(err) = validate_user_buffer(out_ptr, size) {
        return err;
    }
    {
        let sched = SCHEDULER.lock();
        if let Some(proc) = sched.current_process() {
            return check_range_in_aspace(&proc.address_space, out_ptr, size, require_write);
        }
    }
    let cur = CURRENT_PROCESS.lock();
    if let Some(proc) = cur.as_ref() {
        check_range_in_aspace(&proc.address_space, out_ptr, size, require_write)
    } else {
        EPERM
    }
}

fn check_mapped_user_range(out_ptr: usize, size: usize) -> i64 {
    check_mapped_user_range_with_perm(out_ptr, size, true)
}

fn write_user_bytes_in_aspace(
    space: &crate::mm::address_space::AddressSpace,
    user_va: usize,
    data: &[u8],
) -> Result<(), i64> {
    if data.is_empty() {
        return Ok(());
    }
    validate_user_buffer(user_va, data.len())?;
    let page_sz = crate::mm::page_table::PAGE_SIZE_4K;
    let start_page = user_va & !(page_sz - 1);
    let end_page = (user_va + data.len() - 1) & !(page_sz - 1);
    let mut page = start_page;
    while page <= end_page {
        match space.translate(page) {
            Some((_, flags)) if flags.is_user() && flags.is_writable() && !flags.is_cow() => {}
            _ => return Err(EFAULT),
        }
        page = page.saturating_add(page_sz);
    }
    let mut off = 0usize;
    while off < data.len() {
        let cur_va = user_va + off;
        let (phys, _) = space.translate(cur_va).ok_or(EFAULT)?;
        let chunk = core::cmp::min(data.len() - off, page_sz - (cur_va & (page_sz - 1)));
        let dst = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);
        // SAFETY: validate_user_buffer and per-page user RW checks succeeded for [user_va..user_va+data.len()).
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr().add(off), dst, chunk);
        }
        off += chunk;
    }
    Ok(())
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
    let sched = SCHEDULER.lock();
    let Some(proc) = sched.current_process() else {
        return EPERM;
    };
    match proc.cap_table.get(cap_handle) {
        Ok(cap) => {
            if !cap.rights.contains(CapRights::READ) {
                return EPERM;
            }
            match cap.cap_type {
                CapType::Device(dev_id) if dev_id == expected_dev_id => 0,
                _ => EPERM,
            }
        }
        Err(err) => err,
    }
}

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

    // Check per-process syscall permission bitmap (Bible §8.8 / SP-13 pre-capability scaffolding)
    let (has_perm, has_sched_proc, pid) = {
        let sched = SCHEDULER.lock();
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
        log_warn!("syscall", "Process {} denied syscall {} by permission bitmap (EPERM)", pid, syscall_num);
        context.x[0] = EPERM as u64;
        return;
    }

    if syscall_num == SYS_GETPID {
        context.x[0] = if has_sched_proc {
            pid as u64
        } else {
            CURRENT_PROCESS.lock().as_ref().map(|p| p.pid).unwrap_or(0) as u64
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

    let ret: i64 = match syscall_num {
        SYS_YIELD => {
            // Voluntary yield to next scheduled process; write 0 before saving outgoing context
            context.x[0] = 0;
            SCHEDULER.lock().yield_current(context);
            return;
        }

        SYS_WRITE => {
            let fd = arg0 as usize;
            let buf_ptr = arg1 as usize;
            let count = arg2 as usize;

            // Only stdout (1) and stderr (2) supported in early microkernel
            if fd != 1 && fd != 2 {
                EBADF
            } else if count > 4096 {
                EINVAL
            } else {
                let map_rc = if count == 0 {
                    0
                } else {
                    check_mapped_user_range_with_perm(buf_ptr, count, false)
                };
                if map_rc != 0 {
                    map_rc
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
                    // SAFETY: check_mapped_user_range_with_perm verified [buf_ptr..buf_ptr + count] is mapped to user.
                    let slice = unsafe { core::slice::from_raw_parts(buf_ptr as *const u8, count) };
                    for &b in slice {
                        print!("{}", b as char);
                    }
                    count as i64
                }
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
            return;
        }

        SYS_GETPID => {
            if has_sched_proc {
                pid as i64
            } else {
                CURRENT_PROCESS.lock().as_ref().map(|p| p.pid).unwrap_or(0) as i64
            }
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
            // arg0: ep_handle, arg1: label, arg2: data0, arg3: data1, arg4: cap_transfer_handle (0 = none)
            let ep_handle = arg0 as u32;
            let label = arg1;
            let data = [arg2, arg3, 0, 0];
            let transfer_handle = if arg4 != 0 && arg4 != 0xFFFF_FFFF && arg4 != u64::MAX {
                Some(arg4 as u32)
            } else {
                None
            };

            let mut sched = SCHEDULER.lock();
            if let Some(proc) = sched.current_process() {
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

                // Validate transferred capability has GRANT authority and record lineage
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
                            Some(cloned)
                        }
                        Err(err) => return context.x[0] = err as u64,
                    }
                } else {
                    None
                };

                let msg = IpcMessage::new(label, data, transfer_handle);
                let send_res = ENDPOINT_REGISTRY.lock().send(sender_pid, ep_id, msg, transferred_cap);
                match send_res {
                    Ok(IpcSendResult::RendezvousDelivered { receiver_pid }) => {
                        let packed = pack_ipc_msg_bytes(&msg);
                        sched.wake_process(receiver_pid, |recv_proc| {
                            let recv_out_buf = recv_proc.context.x[1] as usize;
                            let recv_cap_h = if let Some(cap) = transferred_cap {
                                recv_proc.cap_table.insert(cap).map(|h| h as u64).unwrap_or(0)
                            } else {
                                0
                            };
                            recv_proc.context.x[1] = recv_cap_h;
                            let w_res = if recv_out_buf != 0 {
                                write_user_bytes_in_aspace(&recv_proc.address_space, recv_out_buf, &packed)
                            } else {
                                Ok(())
                            };
                            recv_proc.context.x[0] = match w_res {
                                Ok(()) => 0,
                                Err(err) => err as u64,
                            };
                        });
                        0
                    }
                    Ok(IpcSendResult::SenderQueued) => {
                        context.x[0] = 0;
                        let switched = sched.block_current_and_schedule(context);
                        drop(sched);
                        if !switched {
                            terminate_current_process(-11);
                        }
                        return;
                    }
                    Err(err) => err,
                }
            } else {
                EPERM
            }
        }

        SYS_IPC_RECV => {
            // arg0: ep_handle, arg1: out_buf_ptr (writes [label, d0..d3], returns received cap handle in x1)
            let ep_handle = arg0 as u32;
            let out_buf = arg1 as usize;

            if out_buf != 0 {
                let map_rc = check_mapped_user_range(out_buf, 40);
                if map_rc != 0 {
                    return context.x[0] = map_rc as u64;
                }
            }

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

                let recv_res = ENDPOINT_REGISTRY.lock().recv(receiver_pid, ep_id);
                match recv_res {
                    Ok(IpcRecvResult::RendezvousReceived { sender_pid, msg, transferred_cap }) => {
                        let recv_cap_h = if let Some(cap) = transferred_cap {
                            proc.cap_table.insert(cap).map(|h| h as u64).unwrap_or(0)
                        } else {
                            0
                        };
                        let w_res = if out_buf != 0 {
                            let packed = pack_ipc_msg_bytes(&msg);
                            write_user_bytes_in_aspace(&proc.address_space, out_buf, &packed)
                        } else {
                            Ok(())
                        };
                        context.x[1] = recv_cap_h;
                        sched.wake_process(sender_pid, |sender_proc| {
                            sender_proc.context.x[0] = 0;
                        });
                        match w_res {
                            Ok(()) => 0,
                            Err(err) => err,
                        }
                    }
                    Ok(IpcRecvResult::ReceiverQueued) => {
                        context.x[1] = out_buf as u64;
                        let switched = sched.block_current_and_schedule(context);
                        drop(sched);
                        if !switched {
                            terminate_current_process(-11);
                        }
                        return;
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

            if status_ptr != 0 {
                let map_rc = check_mapped_user_range(status_ptr, core::mem::size_of::<i32>());
                if map_rc != 0 {
                    return context.x[0] = map_rc as u64;
                }
            }

            let caller_pid = SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);

            if let Some((child_pid, exit_status)) =
                crate::task::PROCESS_MANAGER.lock().reap_child(caller_pid, target_child_pid)
            {
                if status_ptr != 0 {
                    // SAFETY: check_mapped_user_range validated user RW page mappings above.
                    unsafe {
                        core::ptr::write_unaligned(status_ptr as *mut i32, exit_status);
                    }
                }
                child_pid as i64
            } else {
                0
            }
        }

        SYS_SPAWN => {
            // Unmanifested process creation strictly forbidden from EL0 userspace
            log_warn!("syscall", "SYS_SPAWN called from userspace without manifest: EPERM");
            EPERM
        }

        SYS_FB_INFO => {
            // arg0: Device(1) display cap handle, arg1: *mut SyscallFbInfo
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
            // SAFETY: validate_user_buffer and per-page TTBR0 translation checks succeeded above.
            unsafe {
                core::ptr::write_unaligned(out_ptr as *mut SyscallFbInfo, info);
            }
            0
        }

        SYS_TOUCH_POLL => {
            // arg0: Device(2) input cap handle, arg1: *mut SyscallTouchEvent
            let cap_rc = verify_device_read_cap(arg0 as u32, 2);
            if cap_rc != 0 {
                return context.x[0] = cap_rc as u64;
            }
            let out_ptr = arg1 as usize;
            let map_rc = check_mapped_user_range(out_ptr, core::mem::size_of::<SyscallTouchEvent>());
            if map_rc != 0 {
                return context.x[0] = map_rc as u64;
            }
            let popped = UX_INPUT_QUEUE.lock().pop_event();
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
            // SAFETY: validate_user_buffer and per-page TTBR0 translation checks succeeded above.
            unsafe {
                core::ptr::write_unaligned(out_ptr as *mut SyscallTouchEvent, ev_out);
            }
            rc
        }

        SYS_SHM_MAP => {
            // arg0: MemoryRegion cap handle, arg1: requested page-aligned user VA
            let cap_handle = arg0 as u32;
            let virt_addr = arg1 as usize;
            let page_sz = crate::mm::page_table::PAGE_SIZE_4K;

            let mut sched = SCHEDULER.lock();
            let Some(proc) = sched.current_process_mut() else {
                return context.x[0] = EPERM as u64;
            };
            let (phys_base, size, writable) = match proc.cap_table.get(cap_handle) {
                Ok(cap) => {
                    if !cap.rights.contains(CapRights::READ) {
                        return context.x[0] = EPERM as u64;
                    }
                    let wr = cap.rights.contains(CapRights::WRITE);
                    match cap.cap_type {
                        CapType::MemoryRegion { base, size } => (base, size, wr),
                        _ => return context.x[0] = EPERM as u64,
                    }
                }
                Err(err) => return context.x[0] = err as u64,
            };

            if size == 0 || size % page_sz != 0 || phys_base % page_sz != 0 || virt_addr % page_sz != 0 {
                return context.x[0] = EINVAL as u64;
            }
            let Some(end_addr) = virt_addr.checked_add(size - 1) else {
                return context.x[0] = EFAULT as u64;
            };
            if !is_valid_user_address(virt_addr) || !is_valid_user_address(end_addr) {
                return context.x[0] = EFAULT as u64;
            }

            let flags = if writable {
                crate::mm::page_table::PageTableFlags::USER_DATA
            } else {
                crate::mm::page_table::PageTableFlags(
                    crate::mm::page_table::PageTableFlags::USER_COW.0 & !crate::mm::page_table::PTE_COW,
                )
            };
            let pages = size / page_sz;
            let mut chk_i = 0usize;
            while chk_i < pages {
                if proc.address_space.translate(virt_addr + chk_i * page_sz).is_some() {
                    return context.x[0] = EINVAL as u64;
                }
                chk_i += 1;
            }
            let asid = proc.address_space.asid();
            for i in 0..pages {
                let u_v = virt_addr + i * page_sz;
                let u_p = phys_base + i * page_sz;
                if proc.address_space.page_table_mut().map_page_4k(u_v, u_p, flags).is_err() {
                    for r in 0..i {
                        let _ = proc.address_space.page_table_mut().unmap_page_4k_asid(virt_addr + r * page_sz, asid);
                    }
                    return context.x[0] = ENOMEM as u64;
                }
            }
            // SAFETY: Ensure page-table updates for mapped user SHM pages are visible across EL1/EL0.
            unsafe {
                core::arch::asm!("dsb ish", "isb", options(nostack));
            }
            virt_addr as i64
        }

        SYS_TIME_GET => {
            // arg0: *mut SyscallTimeInfo in mapped RW user memory (zero-MMIO-privilege read-only snapshot).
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
            // SAFETY: check_mapped_user_range verified [out_ptr..out_ptr + size] is valid RW user memory.
            unsafe {
                core::ptr::write_unaligned(out_ptr as *mut SyscallTimeInfo, info);
            }
            0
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
    use crate::task::process::{Process, ProcessState, DEFAULT_SYSCALL_MASK};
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
    SCHEDULER.lock().set_current(Some(test_proc));

    // 1. Fail-closed checks: missing/unprivileged handles & NULL-trap VA rejection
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
    ctx.x[1] = 0x0000_1000; // INV-MEM-001 NULL-trap zone
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, EFAULT);

    // 2. Valid SYS_FB_INFO dispatch
    ctx.x[8] = SYS_FB_INFO;
    ctx.x[0] = fb_cap as u64;
    ctx.x[1] = scratch_va as u64;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, 0);
    // SAFETY: scratch_va was mapped RW at 0x0050_0000 in active TTBR0_EL1.
    let fb_info = unsafe { core::ptr::read_unaligned(scratch_va as *const SyscallFbInfo) };
    assert!(fb_info.width > 0 && fb_info.height > 0 && fb_info.bpp == 32);

    // 3. SYS_TOUCH_POLL least-privilege denial on Device(1), then empty -> queued event -> empty on Device(2)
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

    // 4. SYS_SHM_MAP NULL-zone rejection and cross-granule 4x4KB mapping
    ctx.x[8] = SYS_SHM_MAP;
    ctx.x[0] = shm_cap as u64;
    ctx.x[1] = 0x0001_0000;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as i64, EFAULT);

    ctx.x[8] = SYS_SHM_MAP;
    ctx.x[0] = shm_cap as u64;
    ctx.x[1] = shm_va as u64;
    handle_syscall(&mut ctx);
    assert_eq!(ctx.x[0] as usize, shm_va);

    // SAFETY: shm_va..shm_va+16384 is mapped to shm_phys via SYS_SHM_MAP; PHYS_DIRECT_MAP exposes shm_phys.
    unsafe {
        let u_ptr = (shm_va + PAGE_SIZE_4K) as *mut u32;
        u_ptr.write_volatile(0xCAFE_BABE);
        let k_ptr = (PHYS_DIRECT_MAP + shm_phys + PAGE_SIZE_4K) as *const u32;
        assert_eq!(k_ptr.read_volatile(), 0xCAFE_BABE);
    }

    // Reclaim SHM mappings & test address space cleanly without leaking frames
    let mut restored_proc = SCHEDULER.lock().take_current().expect("Reclaim test proc");
    let asid = restored_proc.address_space.asid();
    for i in 0..4 {
        let _ = restored_proc
            .address_space
            .page_table_mut()
            .unmap_page_4k_asid(shm_va + i * PAGE_SIZE_4K, asid);
    }
    // SAFETY: Restore saved TTBR0_EL1 before tearing down temporary ASID 99 page tables.
    unsafe {
        core::arch::asm!("dsb ishst", "msr ttbr0_el1, {}", "isb", in(reg) saved_ttbr0, options(nostack));
    }
    restored_proc.address_space.destroy();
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

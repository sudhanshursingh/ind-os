//! Shared Safe ARM64 EL0 Syscall ABI & Request/Response Structs
//!
//! Used by `el0_daemon_rt.s` (via `indus_el0_daemon_step`) across all native EL0
//! user daemons (`init`, `devmgr`, `logd`, `uxd`) with **0 `unsafe`** in Rust (`Rule N-04`).

pub const EL0_OP_EXIT: u64 = 0;
pub const EL0_OP_SYSCALL: u64 = 1;
pub const EL0_OP_SHM_WRITE: u64 = 2;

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

pub const O_RDONLY: u64 = 1;
pub const O_WRONLY: u64 = 2;
pub const O_RDWR: u64 = 3;
pub const O_CREAT: u64 = 4;
pub const O_APPEND: u64 = 8;
pub const O_TRUNC: u64 = 16;

pub const PROT_NONE: u64 = 0;
pub const PROT_READ: u64 = 1 << 0;
pub const PROT_WRITE: u64 = 1 << 1;
pub const PROT_EXEC: u64 = 1 << 2;

pub const IPC_FLAG_NONBLOCK: u64 = 1 << 63;
pub const SYS_WAIT_WNOHANG: u64 = 1;

pub const KERNEL_CAP_READ: u64 = 1 << 0;
pub const KERNEL_CAP_WRITE: u64 = 1 << 1;
pub const KERNEL_CAP_GRANT: u64 = 1 << 2;
pub const KERNEL_CAP_CALL: u64 = 1 << 3;

/// Negative errno constants returned by IndK syscalls.
pub const EPERM: i64 = -1;
pub const ENOENT: i64 = -2;
pub const EBADF: i64 = -9;
pub const ENOMEM: i64 = -12;
pub const EACCES: i64 = -13;
pub const EFAULT: i64 = -14;
pub const EINVAL: i64 = -22;
pub const ETIMEDOUT: i64 = -110;
pub const ECONNREFUSED: i64 = -111;

/// IPC labels for EL0 multi-daemon coordination (`DEF-001` / `DEBT-05`).
pub const IPC_LBL_HANDOUT_LOG_EP: u64 = 0x4841_0001;
pub const IPC_LBL_HANDOUT_SHM: u64 = 0x4841_0002;
pub const IPC_LBL_DEVMGR_ONLINE: u64 = 0xDE01_0001;
pub const IPC_LBL_UXD_FRAME: u64 = 0x5558_0001;
pub const IPC_LBL_INIT_DONE: u64 = 0x494E_4954;

/// Shared scanout verification header magic written by `uxd` in EL0 across `SYS_SHM_MAP`.
pub const UXD_SHM_MAGIC: u32 = 0x5558_4431; // "UXD1"

/// C-ABI response block populated by `el0_daemon_rt.s` after each `svc #0` or `OP_SHM_WRITE`.
/// Must stay synchronized with byte offsets in `userspace/libindus/el0_daemon_rt.s` (`96 bytes`).
#[repr(C)]
pub struct El0Resp {
    pub x0: i64,               // +0
    pub x1: u64,               // +8
    pub boot_args: [u64; 6],   // +16..+64
    pub shm_readback: [u32; 8],// +64..+96
}

/// C-ABI request & inline mapped user stack buffers consumed by `el0_daemon_rt.s` (`352 bytes`).
#[repr(C)]
pub struct El0Req {
    pub op: u64,               // +0
    pub syscall_num: u64,      // +8
    pub args: [u64; 6],        // +16..+64
    pub shm_words: [u32; 8],   // +64..+96
    pub io_words: [u64; 8],    // +96..+160 (64B mapped stack I/O buffer)
    pub msg_buf: [u8; 128],    // +160..+288 (128B mapped stack stdout buffer)
    pub state: [u64; 8],       // +288..+352 (64B cross-phase state preserved on stack)
}

impl El0Req {
    pub fn reset_cmd(&mut self) {
        self.op = EL0_OP_EXIT;
        self.syscall_num = 0;
        self.args = [0; 6];
    }

    pub fn set_exit(&mut self, code: i64) -> u64 {
        self.reset_cmd();
        self.op = EL0_OP_EXIT;
        self.args[0] = code as u64;
        0
    }

    pub fn set_syscall(&mut self, num: u64, a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> u64 {
        self.op = EL0_OP_SYSCALL;
        self.syscall_num = num;
        self.args = [a0, a1, a2, a3, a4, 0];
        1
    }

    pub fn set_write_bytes(&mut self, msg: &[u8]) -> u64 {
        let len = msg.len().min(self.msg_buf.len());
        let mut i = 0;
        while i < len {
            self.msg_buf[i] = msg[i];
            i += 1;
        }
        let ptr = self.msg_buf.as_ptr() as u64;
        self.set_syscall(SYS_WRITE, 1, ptr, len as u64, 0, 0)
    }

    pub fn set_yield(&mut self) -> u64 {
        self.set_syscall(SYS_YIELD, 0, 0, 0, 0, 0)
    }

    pub fn set_cap_mint(&mut self, src_handle: u64, new_rights: u64, badge: u64) -> u64 {
        self.set_syscall(SYS_CAP_MINT, src_handle, new_rights, badge, 0, 0)
    }

    pub fn set_ipc_send(&mut self, ep_handle: u64, label: u64, d0: u64, d1: u64, transfer_cap: u64) -> u64 {
        self.set_syscall(SYS_IPC_SEND, ep_handle, label, d0, d1, transfer_cap)
    }

    pub fn set_ipc_recv(&mut self, ep_handle: u64) -> u64 {
        self.io_words = [0; 8];
        let ptr = self.io_words.as_mut_ptr() as u64;
        self.set_syscall(SYS_IPC_RECV, ep_handle, ptr, 0, 0, 0)
    }

    pub fn set_waitpid(&mut self, child_pid: u64) -> u64 {
        self.io_words[0] = 0;
        let ptr = self.io_words.as_mut_ptr() as u64;
        self.set_syscall(SYS_WAITPID, child_pid, ptr, 0, 0, 0)
    }

    pub fn set_fb_info(&mut self, dev_cap: u64) -> u64 {
        self.io_words = [0; 8];
        let ptr = self.io_words.as_mut_ptr() as u64;
        self.set_syscall(SYS_FB_INFO, dev_cap, ptr, 0, 0, 0)
    }

    pub fn set_touch_poll(&mut self, dev_cap: u64) -> u64 {
        self.io_words = [0; 8];
        let ptr = self.io_words.as_mut_ptr() as u64;
        self.set_syscall(SYS_TOUCH_POLL, dev_cap, ptr, 0, 0, 0)
    }

    pub fn set_shm_map(&mut self, mem_cap: u64, user_va: u64) -> u64 {
        self.set_syscall(SYS_SHM_MAP, mem_cap, user_va, 0, 0, 0)
    }

    pub fn set_time_get(&mut self) -> u64 {
        self.io_words = [0; 8];
        let ptr = self.io_words.as_mut_ptr() as u64;
        self.set_syscall(SYS_TIME_GET, ptr, 0, 0, 0, 0)
    }

    pub fn set_shm_write(&mut self, mapped_va: u64, words: [u32; 8]) -> u64 {
        self.op = EL0_OP_SHM_WRITE;
        self.args = [mapped_va, 0, 0, 0, 0, 0];
        self.shm_words = words;
        1
    }

    pub fn waitpid_status(&self) -> i32 {
        (self.io_words[0] & 0xFFFF_FFFF) as u32 as i32
    }

    pub fn fb_width(&self) -> u32 {
        (self.io_words[0] & 0xFFFF_FFFF) as u32
    }

    pub fn fb_height(&self) -> u32 {
        (self.io_words[0] >> 32) as u32
    }

    pub fn fb_pitch(&self) -> u32 {
        (self.io_words[1] & 0xFFFF_FFFF) as u32
    }

    pub fn fb_bpp(&self) -> u32 {
        (self.io_words[1] >> 32) as u32
    }

    pub fn time_utc_epoch_sec(&self) -> i64 {
        self.io_words[0] as i64
    }

    pub fn time_monotonic_ms(&self) -> u64 {
        self.io_words[1]
    }

    pub fn time_cntfrq_hz(&self) -> u64 {
        self.io_words[2]
    }

    pub fn time_subsec_ms(&self) -> u32 {
        (self.io_words[3] & 0xFFFF_FFFF) as u32
    }

    pub fn time_tz_offset_sec(&self) -> i32 {
        (self.io_words[3] >> 32) as u32 as i32
    }

    pub fn time_source_kind(&self) -> u32 {
        (self.io_words[4] & 0xFFFF_FFFF) as u32
    }

    pub fn time_clock_24h(&self) -> bool {
        ((self.io_words[4] >> 32) & 0xFF) != 0
    }

    pub fn time_wall_valid(&self) -> bool {
        ((self.io_words[4] >> 40) & 0xFF) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    #[test]
    fn el0_abi_struct_layout_exact() {
        assert_eq!(size_of::<El0Resp>(), 96);
        assert_eq!(size_of::<El0Req>(), 352);

        let resp = El0Resp {
            x0: 0,
            x1: 0,
            boot_args: [0; 6],
            shm_readback: [0; 8],
        };
        let r_base = &resp as *const El0Resp as usize;
        assert_eq!((&resp.x1 as *const u64 as usize) - r_base, 8);
        assert_eq!((&resp.boot_args as *const [u64; 6] as usize) - r_base, 16);
        assert_eq!((&resp.shm_readback as *const [u32; 8] as usize) - r_base, 64);

        let req = El0Req {
            op: 0,
            syscall_num: 0,
            args: [0; 6],
            shm_words: [0; 8],
            io_words: [0; 8],
            msg_buf: [0; 128],
            state: [0; 8],
        };
        let q_base = &req as *const El0Req as usize;
        assert_eq!((&req.syscall_num as *const u64 as usize) - q_base, 8);
        assert_eq!((&req.args as *const [u64; 6] as usize) - q_base, 16);
        assert_eq!((&req.shm_words as *const [u32; 8] as usize) - q_base, 64);
        assert_eq!((&req.io_words as *const [u64; 8] as usize) - q_base, 96);
        assert_eq!((&req.msg_buf as *const [u8; 128] as usize) - q_base, 160);
        assert_eq!((&req.state as *const [u64; 8] as usize) - q_base, 288);
    }
}

//! Ind OS User Experience Compositor & Client Daemon EL0 Binary (`uxd.indbin`, `DEF-001`)
//!
//! Genuine EL0 ARM64 compositor & display/input verification service (`0 unsafe` in `.rs`):
//! 1. Verifies zero ambient authority prior to IPC capability handout (`EBADF` on `SYS_SHM_MAP`)
//! 2. Blocks in `SYS_IPC_RECV` to accept delegated `logd` endpoint + scanout `SHM` capabilities from `devmgr`
//! 3. Verifies cross-device least-privilege isolation (`Device(1)` FB cap denied on `SYS_TOUCH_POLL` -> `EPERM`)
//!    and NULL trap enforcement (`SYS_SHM_MAP(..., 0)` -> `< 0`)
//! 4. Queries `SYS_FB_INFO(Device(1))` and `SYS_TOUCH_POLL(Device(2))` from EL0
//! 5. Maps 16KB shared scanout region (`SYS_SHM_MAP`), executes safe `ux::CompositorEngine` damage composition,
//!    writes pixel/header words directly to mapped EL0 SHM (`0x0060_0000`), verifies readback, reports to `logd`, and exits cleanly.

#![no_std]
#![no_main]

use core::panic::PanicInfo;
use indus_core::el0_abi::{
    El0Req, El0Resp, EBADF, EFAULT, EINVAL, EPERM, IPC_LBL_HANDOUT_LOG_EP, IPC_LBL_HANDOUT_SHM,
    IPC_LBL_UXD_FRAME, KERNEL_CAP_READ, KERNEL_CAP_WRITE, SYS_FB_INFO, SYS_WRITE, UXD_SHM_MAGIC,
};
use ux::{CompositorEngine, CompositorError, Rect, CAP_DISPLAY_RENDER};

#[no_mangle]
pub extern "C" fn indus_el0_daemon_step(phase: u64, resp: &El0Resp, req: &mut El0Req) -> u64 {
    let ep_handout = resp.boot_args[0];
    let fb_dev_cap = resp.boot_args[1];
    let touch_dev_cap = resp.boot_args[2];

    match phase {
        0 => {
            // Zero ambient authority: ungranted SHM handle MUST return EBADF before handout
            req.set_shm_map(0xDEAD_0001, 0x0060_0000)
        }
        1 => {
            if resp.x0 != EBADF {
                return req.set_exit(-20);
            }
            req.set_ipc_recv(ep_handout)
        }
        2 => {
            if resp.x0 != 0 || req.io_words[0] != IPC_LBL_HANDOUT_LOG_EP || resp.x1 == 0 {
                return req.set_exit(-21);
            }
            req.state[0] = resp.x1; // delegated log endpoint cap
            req.set_ipc_recv(ep_handout)
        }
        3 => {
            if resp.x0 != 0 || req.io_words[0] != IPC_LBL_HANDOUT_SHM || resp.x1 == 0 {
                return req.set_exit(-22);
            }
            req.state[1] = resp.x1; // delegated SHM cap
            req.state[2] = req.io_words[1]; // target VA (0x0060_0000)
            // Mint non-GRANT RW SHM handle cleanly before testing escalation rejection
            req.set_cap_mint(req.state[1], KERNEL_CAP_READ | KERNEL_CAP_WRITE, 0x5558)
        }
        4 => {
            if resp.x0 <= 0 {
                return req.set_exit(-23);
            }
            req.state[5] = resp.x0 as u64; // attenuated RW SHM handle without GRANT
            req.set_cap_mint(req.state[5], KERNEL_CAP_READ, 0x5558)
        }
        5 => {
            if resp.x0 != EPERM {
                return req.set_exit(-24);
            }
            // Least-privilege device separation: Device(1) FB cap MUST be rejected by SYS_TOUCH_POLL
            req.set_touch_poll(fb_dev_cap)
        }
        6 => {
            if resp.x0 != EPERM {
                return req.set_exit(-25);
            }
            // NULL VA boundary enforcement (INV-MEM-001)
            req.set_shm_map(req.state[5], 0)
        }
        7 => {
            if resp.x0 >= 0 {
                return req.set_exit(-26);
            }
            // W^X / RO-page write target rejection: writing SYS_FB_INFO to USER_CODE 0x0040_0000 must return EFAULT
            req.set_syscall(SYS_FB_INFO, fb_dev_cap, 0x0040_0000, 0, 0, 0)
        }
        8 => {
            if resp.x0 != EFAULT {
                return req.set_exit(-27);
            }
            // Unmapped user read rejection: SYS_WRITE from unmapped 0x0090_0000 must return EFAULT cleanly
            req.set_syscall(SYS_WRITE, 1, 0x0090_0000, 16, 0, 0)
        }
        9 => {
            if resp.x0 != EFAULT {
                return req.set_exit(-28);
            }
            // SHM collision rejection: cannot map over existing mapped USER_CODE 0x0040_0000
            req.set_shm_map(req.state[5], 0x0040_0000)
        }
        10 => {
            if resp.x0 != EINVAL {
                return req.set_exit(-29);
            }
            req.set_fb_info(fb_dev_cap)
        }
        11 => {
            let fb_w = req.fb_width();
            let fb_h = req.fb_height();
            let bpp = req.fb_bpp();
            if resp.x0 != 0 || fb_w == 0 || fb_h == 0 || bpp != 32 {
                return req.set_exit(-30);
            }
            req.state[3] = ((fb_w as u64) << 32) | (fb_h as u64);
            req.set_touch_poll(touch_dev_cap)
        }
        12 => {
            if resp.x0 < 0 {
                return req.set_exit(-31);
            }
            req.state[4] = resp.x0 as u64; // polled event indicator
            req.set_shm_map(req.state[5], req.state[2])
        }
        13 => {
            if resp.x0 < 0 || (resp.x0 as u64) != req.state[2] {
                return req.set_exit(-32);
            }
            let fb_w = (req.state[3] >> 32) as u32;
            let fb_h = (req.state[3] & 0xFFFF_FFFF) as u32;

            // Exercise safe ux::CompositorEngine invariant gates & zero-heap damage composition in EL0
            let mut comp = CompositorEngine::new();
            if comp.create_surface(CAP_DISPLAY_RENDER, 4, Rect::new(0, 0, fb_w, fb_h), true)
                != Err(CompositorError::PermissionDenied)
            {
                return req.set_exit(-33);
            }
            let Ok(win_id) = comp.create_surface(CAP_DISPLAY_RENDER, 4, Rect::new(0, 0, fb_w, fb_h), false) else {
                return req.set_exit(-34);
            };
            if comp.post_damage(win_id, Rect::new(0, 0, fb_w, 64)).is_err()
                || comp.post_damage(win_id, Rect::new(36, 160, 1008, 220)).is_err()
            {
                return req.set_exit(-35);
            }

            let words = [
                UXD_SHM_MAGIC,
                fb_w,
                fb_h,
                0xFF0E_0F14, // TOK_COLOR_BASE_0 ARGB
                0xFF7C_6CFF, // TOK_COLOR_ACCENT ARGB
                0xFF4C_D9A6, // TOK_COLOR_OK ARGB
                2,           // composed dirty rect count
                0x5558_0001u32 ^ fb_w ^ fb_h,
            ];
            req.set_shm_write(req.state[2], words)
        }
        14 => {
            let fb_w = (req.state[3] >> 32) as u32;
            let fb_h = (req.state[3] & 0xFFFF_FFFF) as u32;
            if resp.shm_readback[0] != UXD_SHM_MAGIC
                || resp.shm_readback[1] != fb_w
                || resp.shm_readback[2] != fb_h
                || resp.shm_readback[6] != 2
                || resp.shm_readback[7] != (0x5558_0001u32 ^ fb_w ^ fb_h)
            {
                return req.set_exit(-36);
            }
            req.set_ipc_send(req.state[0], IPC_LBL_UXD_FRAME, req.state[3], UXD_SHM_MAGIC as u64, 0)
        }
        15 => {
            if resp.x0 != 0 {
                return req.set_exit(-37);
            }
            req.set_time_get()
        }
        16 => {
            if resp.x0 != 0 || req.time_cntfrq_hz() == 0 {
                return req.set_exit(-38);
            }
            req.set_write_bytes(b"[EL0:UXD] DEF-001 compositor SHM render, FB/Touch caps & EPERM isolation PASS\n")
        }
        _ => req.set_exit(0),
    }
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

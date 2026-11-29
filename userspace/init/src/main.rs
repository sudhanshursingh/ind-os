//! Ind OS Root Init Supervisor EL0 Binary (`initd.indbin`, `DEBT-05`)
//!
//! Runs in ARM64 EL0 (`4KB TG0`, isolated ASID) as service parent supervisor:
//! 1. Validates service DAG startup ordering via `indus_init::InitSubsystem`
//! 2. Awaits `logd` IPC completion signal over `ep_ctrl` (`SYS_IPC_RECV`)
//! 3. Reaps all child service processes (`devmgr`, `uxd`, `logd`) via `SYS_WAITPID(0)`
//! 4. Asserts clean zero-status child exits and terminates cleanly (`SYS_EXIT(0)`).

#![no_std]
#![no_main]

use core::panic::PanicInfo;
use indus_core::el0_abi::{El0Req, El0Resp, IPC_LBL_INIT_DONE};
use indus_init::{InitSubsystem, MAX_SERVICES};

const LAST_OP_YIELD: u64 = 1;
const LAST_OP_WAITPID: u64 = 2;

#[no_mangle]
pub extern "C" fn indus_el0_daemon_step(phase: u64, resp: &El0Resp, req: &mut El0Req) -> u64 {
    let ep_ctrl = resp.boot_args[0];
    let expected_children = resp.boot_args[1];

    match phase {
        0 => {
            let mut init = InitSubsystem::new();
            if init.load_baseline().is_err() {
                return req.set_exit(-40);
            }
            let mut order = [""; MAX_SERVICES];
            let Ok(cnt) = init.resolve_startup_order(&mut order) else {
                return req.set_exit(-41);
            };
            if cnt != 4 || order[0] != "auditd" {
                return req.set_exit(-42);
            }
            req.set_ipc_recv(ep_ctrl)
        }
        1 => {
            if resp.x0 != 0 || req.io_words[0] != IPC_LBL_INIT_DONE {
                return req.set_exit(-43);
            }
            req.state[0] = 0; // reaped child count
            req.state[1] = 0; // bounded wait retries
            req.state[2] = 0; // printed banner flag
            req.state[3] = LAST_OP_WAITPID;
            req.set_waitpid(0)
        }
        _ => {
            if req.state[2] == 1 {
                return req.set_exit(0);
            }
            if req.state[3] == LAST_OP_WAITPID && resp.x0 > 0 {
                if req.waitpid_status() != 0 {
                    return req.set_exit(-44);
                }
                req.state[0] += 1;
                if req.state[0] >= expected_children {
                    req.state[2] = 1;
                    return req.set_write_bytes(
                        b"[EL0:INITD] Multi-daemon EL0 IPC (init+devmgr+logd+uxd, FB/Touch/SHM, reap) PASS\n",
                    );
                }
                req.state[3] = LAST_OP_WAITPID;
                return req.set_waitpid(0);
            }
            req.state[1] += 1;
            if req.state[1] > 256 {
                return req.set_exit(-45);
            }
            if req.state[3] == LAST_OP_WAITPID {
                req.state[3] = LAST_OP_YIELD;
                req.set_yield()
            } else {
                req.state[3] = LAST_OP_WAITPID;
                req.set_waitpid(0)
            }
        }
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

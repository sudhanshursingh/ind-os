//! Ind OS Unified Log Bus Daemon EL0 Binary (`logd.indbin`, `DEBT-05`)
//!
//! Runs in ARM64 EL0 (`4KB TG0`, isolated ASID):
//! 1. Blocks in `SYS_IPC_RECV` to collect real IPC reports from both `devmgr` and `uxd`
//! 2. Verifies `indus_logd::LogBus` privacy redaction (`INV-LOG-001`) + `WhyExplanationEngine` in EL0
//! 3. Signals completion to `initd` over `SYS_IPC_SEND` and exits cleanly (`SYS_EXIT(0)`).

#![no_std]
#![no_main]

use core::panic::PanicInfo;
use indus_core::el0_abi::{
    El0Req, El0Resp, IPC_LBL_DEVMGR_ONLINE, IPC_LBL_INIT_DONE, IPC_LBL_UXD_FRAME, UXD_SHM_MAGIC,
};
use indus_logd::{DiagnosticCause, LogBus, LogLevel, WhyExplanationEngine};

fn record_ipc_msg(req: &mut El0Req) -> bool {
    let label = req.io_words[0];
    if label == IPC_LBL_DEVMGR_ONLINE {
        req.state[0] |= 1;
        req.state[1] = req.io_words[1];
        true
    } else if label == IPC_LBL_UXD_FRAME {
        if req.io_words[2] != UXD_SHM_MAGIC as u64 {
            return false;
        }
        req.state[0] |= 2;
        req.state[2] = req.io_words[1];
        true
    } else {
        false
    }
}

fn run_el0_logbus_and_redaction(uxd_dim: u64) -> bool {
    let mut bus = LogBus::new();
    let mut why = WhyExplanationEngine::new();
    bus.ingest(
        200,
        LogLevel::SecurityAudit,
        4,
        1002,
        "uxd ipc token:0xdeadbeef secret:el0key ok",
    );
    let Some(entry) = bus.latest_entry() else {
        return false;
    };
    let text = entry.message.as_str();
    if text.contains("deadbeef") || text.contains("el0key") || !text.contains("token:[REDACTED]") {
        return false;
    }
    why.record_failure(
        5002,
        "uxd",
        DiagnosticCause::PermissionDenied,
        "Blocked unprivileged SHM escalation test",
        "Attenuated capability enforced EPERM cleanly",
    );
    uxd_dim != 0 && why.explain(5002).is_some()
}

#[no_mangle]
pub extern "C" fn indus_el0_daemon_step(phase: u64, resp: &El0Resp, req: &mut El0Req) -> u64 {
    let ep_log = resp.boot_args[0];
    let ep_ctrl = resp.boot_args[1];

    match phase {
        0 => req.set_ipc_recv(ep_log),
        1 => {
            if resp.x0 != 0 || !record_ipc_msg(req) {
                return req.set_exit(-50);
            }
            req.set_ipc_recv(ep_log)
        }
        2 => {
            if resp.x0 != 0 || !record_ipc_msg(req) || req.state[0] != 0b11 {
                return req.set_exit(-51);
            }
            if !run_el0_logbus_and_redaction(req.state[2]) {
                return req.set_exit(-52);
            }
            req.set_ipc_send(ep_ctrl, IPC_LBL_INIT_DONE, 2, req.state[2], 0)
        }
        3 => {
            if resp.x0 != 0 {
                return req.set_exit(-53);
            }
            req.set_write_bytes(b"[EL0:LOGD] Multi-sender IPC ingest + privacy redaction + INIT ack PASS\n")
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

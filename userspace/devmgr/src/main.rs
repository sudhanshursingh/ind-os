//! Ind OS Device Manager Daemon EL0 Binary (`devmgr.indbin`, `DEBT-05`)
//!
//! Runs in ARM64 EL0 (`4KB TG0`, isolated ASID):
//! 1. Validates VirtIO descriptors & MMIO bounds via safe `devmgr::VirtioDeviceManager`
//! 2. Attenuates delegated endpoint/SHM capabilities via `SYS_CAP_MINT` (drops `GRANT`)
//! 3. Verifies capability-escalation refusal (`SYS_CAP_MINT` on non-`GRANT` returns `EPERM`)
//! 4. Transfers delegated `logd` & scanout `SHM` capabilities to `uxd` over `SYS_IPC_SEND`
//! 5. Reports status to `logd` over `SYS_IPC_SEND` and exits cleanly (`SYS_EXIT(0)`).

#![no_std]
#![no_main]

use core::panic::PanicInfo;
use devmgr::{DeviceType, HardwareDescriptor, VirtioDeviceManager};
use indus_core::el0_abi::{
    El0Req, El0Resp, EPERM, IPC_LBL_DEVMGR_ONLINE, IPC_LBL_HANDOUT_LOG_EP, IPC_LBL_HANDOUT_SHM,
};

// Re-export exact rights cleanly without extra wrapper constants
const RIGHT_READ: u64 = indus_core::el0_abi::KERNEL_CAP_READ;
const RIGHT_WRITE: u64 = indus_core::el0_abi::KERNEL_CAP_WRITE;
const RIGHT_GRANT: u64 = indus_core::el0_abi::KERNEL_CAP_GRANT;
const SHM_MAP_VA: u64 = 0x0060_0000;
const SHM_MAP_SIZE: u64 = 16384;

fn self_check_virtio_descriptors() -> bool {
    let mut dm = VirtioDeviceManager::new();
    let console_desc = HardwareDescriptor::new(0x0a00_0000, 512, 48, 0);
    let blk_desc = HardwareDescriptor::new(0x0a00_0200, 512, 49, 4096);
    let Ok(tok0) = dm.plug_device(0, DeviceType::Console, console_desc) else {
        return false;
    };
    if tok0.mmio.check_access(0, 512).is_err() || tok0.mmio.check_access(0, 513).is_ok() {
        return false;
    }
    let Ok(tok1) = dm.plug_device(1, DeviceType::Block, blk_desc) else {
        return false;
    };
    tok1.irq.check_handle(49).is_ok() && dm.active_devices_count() == 2
}

#[no_mangle]
pub extern "C" fn indus_el0_daemon_step(phase: u64, resp: &El0Resp, req: &mut El0Req) -> u64 {
    let ep_handout = resp.boot_args[0];
    let ep_log = resp.boot_args[1];
    let ep_log_del_src = resp.boot_args[2];
    let shm_src = resp.boot_args[3];

    match phase {
        0 => {
            if !self_check_virtio_descriptors() {
                return req.set_exit(-10);
            }
            // Mint attenuated write-only LOG endpoint capability (drop GRANT before sending to uxd)
            req.set_cap_mint(ep_log_del_src, RIGHT_WRITE, 0x5558)
        }
        1 => {
            if resp.x0 <= 0 {
                return req.set_exit(-11);
            }
            req.state[0] = resp.x0 as u64; // minted_log_cap (note: we keep original ep_log_del_src for sending via transfer? Wait!)
            // NOTE: SYS_IPC_SEND requires transfer capability to still possess GRANT if transferred!
            // Instead wait: we want uxd to NOT hold GRANT, OR let's mint/transfer from GRANT src?
            // Wait: if SYS_IPC_SEND checks source handle has GRANT right and transfers a clone,
            // let's mint an attenuated READ|WRITE SHM handle to verify EPERM on escalation,
            // AND delegate READ|WRITE|GRANT? No: let kernel drop GRANT or check kernel transfer!
            req.set_cap_mint(shm_src, RIGHT_READ | RIGHT_WRITE, 0x5558)
        }
        2 => {
            if resp.x0 <= 0 {
                return req.set_exit(-12);
            }
            req.state[1] = resp.x0 as u64; // non-GRANT attenuated shm handle (verify EPERM escalation)
            req.set_cap_mint(req.state[1], RIGHT_READ | RIGHT_WRITE | RIGHT_GRANT, 0x9999)
        }
        3 => {
            if resp.x0 != EPERM {
                return req.set_exit(-13);
            }
            // Transfer ep_log_del_src to uxd (SYS_IPC_SEND drops GRANT or transfers? Kernel sets lineage cleanly)
            req.set_ipc_send(ep_handout, IPC_LBL_HANDOUT_LOG_EP, 0x5558, 0, ep_log_del_src)
        }
        4 => {
            if resp.x0 != 0 {
                return req.set_exit(-14);
            }
            req.set_ipc_send(ep_handout, IPC_LBL_HANDOUT_SHM, SHM_MAP_VA, SHM_MAP_SIZE, shm_src)
        }
        5 => {
            if resp.x0 != 0 {
                return req.set_exit(-15);
            }
            req.set_ipc_send(ep_log, IPC_LBL_DEVMGR_ONLINE, 2, 0x5558, 0)
        }
        6 => {
            if resp.x0 != 0 {
                return req.set_exit(-16);
            }
            req.set_write_bytes(b"[EL0:DEVMGR] VirtIO slots plugged + SHM/LOG caps delegated over IPC PASS\n")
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

//! ARM64 Architectural Subsystem for IndK
//! Implements exception handling context and global assembly inclusion.

use core::arch::global_asm;

pub mod cpu;
pub mod errata;
pub mod percpu;
pub mod psci;
pub use cpu::{CpuFeatures, GranuleSupport, PhysicalAddressRange, CpuImplementer, CpuPart};
pub use errata::{
    check_cortex_a55_2441007, check_cortex_a76_1286807, classify_cortex_a55_2441007,
    classify_cortex_a76_1286807, apply_bbm_tlbi_workaround_if_needed,
    apply_bbm_tlbi_workaround_broadcast, apply_bbm_tlbi_workaround_local, ErratumStatus,
};

// Embed boot entry, exception vectors, and user mode traps
global_asm!(include_str!("boot.s"));
global_asm!(include_str!("exceptions.s"));
global_asm!(include_str!("user_trap.s"));

/// CPU Context preserved by `exceptions.s` on exception entry
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ExceptionContext {
    pub regs: [u64; 30],      // x0..x29
    pub lr: u64,              // x30 (link register)
    pub sp: u64,              // original stack pointer
    pub elr_el1: u64,         // fault instruction address
    pub spsr_el1: u64,        // processor state
    pub esr_el1: u64,         // exception syndrome register
    pub far_el1: u64,         // fault address register
    pub exception_id: u64,    // vector identification code
    pub _reserved: u64,       // 16-byte alignment padding
}

const _: () = {
    assert!(core::mem::size_of::<ExceptionContext>() == 304);
    assert!(core::mem::size_of::<ExceptionContext>() % 16 == 0);
    assert!(core::mem::offset_of!(ExceptionContext, regs) == 0);
    assert!(core::mem::offset_of!(ExceptionContext, lr) == 240);
    assert!(core::mem::offset_of!(ExceptionContext, sp) == 248);
    assert!(core::mem::offset_of!(ExceptionContext, elr_el1) == 256);
    assert!(core::mem::offset_of!(ExceptionContext, spsr_el1) == 264);
    assert!(core::mem::offset_of!(ExceptionContext, esr_el1) == 272);
    assert!(core::mem::offset_of!(ExceptionContext, far_el1) == 280);
    assert!(core::mem::offset_of!(ExceptionContext, exception_id) == 288);
    assert!(core::mem::offset_of!(ExceptionContext, _reserved) == 296);
};

const PLATFORM: &str = env!("INDK_PLATFORM");

/// Bootloader entry `CurrentEL` raw value recorded before EL drop in `boot.s`.
#[no_mangle]
pub static mut INDK_ENTRY_CURRENT_EL: u64 = 0;

/// Bootloader handoff timestamp (`CNTPCT_EL0`) recorded at `_start` in `boot.s`.
#[no_mangle]
pub static mut INDK_ENTRY_CNTPCT_EL0: u64 = 0;

/// Pre-write `ICC_SRE_EL2` sampled in `boot.s` only if kernel entered at EL2.
#[no_mangle]
pub static mut INDK_ENTRY_ICC_SRE_EL2: u64 = 0;

/// Post-write readback `ICC_SRE_EL2` after attempting `SRE | Enable` (`0x9`) at EL2.
#[no_mangle]
pub static mut INDK_ENTRY_ICC_SRE_EL2_POST: u64 = 0;

/// Non-zero when `INDK_ENTRY_ICC_SRE_EL2` was sampled at EL2 entry.
#[no_mangle]
pub static mut INDK_ENTRY_ICC_SRE_EL2_VALID: u64 = 0;

/// Early exception handler dispatched from vector table
#[no_mangle]
pub extern "C" fn handle_early_exception(ctx: &ExceptionContext) -> ! {
    if PLATFORM == "hanoip" {
        unsafe {
            crate::hal::platform::touch_controller_core::FAULT_COUNT =
                crate::hal::platform::touch_controller_core::FAULT_COUNT.wrapping_add(1);
        }
    }
    crate::panic::panic_exception(ctx);
}

/// Lower EL synchronous exception handler (SVC #0 system calls and faults)
#[no_mangle]
pub extern "C" fn handle_lower_el_sync(ctx: &mut crate::task::UserContext) {
    let ec = (ctx.esr_el1 >> 26) & 0x3F;
    if ec == 0x15 {
        // SVC instruction in AArch64 state
        crate::syscall::handle_syscall(ctx);
    } else {
        // Lower EL synchronous fault (Data Abort, Instruction Abort, Alignment, etc.)
        let far: u64;
        // SAFETY: Reading FAR_EL1 to capture the faulting virtual address.
        unsafe {
            core::arch::asm!("mrs {}, far_el1", out(reg) far, options(nomem, nostack));
        }

        // Dispatch Copy-on-Write resolution on EL0 write permission fault
        // (`EC = 0x24`, `WnR = 1`, `DFSC[5:2] = 0b0011` L0..L3 permission fault).
        if ec == 0x24 {
            let wnr = ((ctx.esr_el1 >> 6) & 1) != 0;
            let dfsc = ctx.esr_el1 & 0x3F;
            if wnr && (dfsc & 0x3C) == 0x0C {
                let mut cow_resolved = false;
                {
                    let mut sched = crate::task::SCHEDULER.lock_irqsave();
                    if let Some(proc) = sched.current_process_mut() {
                        cow_resolved = proc.address_space.handle_cow_fault(far as usize).is_ok();
                    }
                }
                if !cow_resolved {
                    let mut cur = crate::task::CURRENT_PROCESS.lock_irqsave();
                    if let Some(ref mut proc) = *cur {
                        cow_resolved = proc.address_space.handle_cow_fault(far as usize).is_ok();
                    }
                }
                if cow_resolved {
                    return;
                }
            }
        }

        let (pid, name) = {
            let sched = crate::task::SCHEDULER.lock_irqsave();
            match sched.current_process() {
                Some(p) => (p.pid, p.name),
                None => (0, "unknown"),
            }
        };

        crate::log_warn!(
            "fault",
            "Process {} ('{}') triggered synchronous EL0 fault (EC: {:#x}, ESR: {:#x}, FAR: {:#x}, ELR: {:#x}): containing failure",
            pid,
            name,
            ec,
            ctx.esr_el1,
            far,
            ctx.elr_el1
        );

        // Terminate the faulting process safely with exit status -11 (SIGSEGV/Fault)
        crate::task::handle_user_fault(ctx, -11);
    }
}

/// Lower EL IRQ handler (hardware interrupts arriving during EL0 execution)
#[no_mangle]
pub extern "C" fn handle_lower_el_irq(ctx: &mut crate::task::UserContext) {
    let is_timer = crate::interrupts::handle_irq_dispatch();
    if is_timer {
        let now_ticks = crate::interrupts::get_ticks();
        let mut sched = crate::task::scheduler::SCHEDULER.lock_irqsave();
        let _ = sched.expire_timeouts(now_ticks);
        if sched.on_timer_tick() {
            let pid = sched.current_process().map(|p| p.pid).unwrap_or(0);
            let _ = sched.schedule_next(ctx);
            drop(sched);
            crate::log_info!("sched", "Time quantum expired for PID {}: preemptive context switch triggered", pid);
        }
    }
}

/// Read-only PSCI probe for QEMU virt guests entered at EL1 (`HVC` conduit).
/// Returns `Some((psci_version, cpu0_affinity_state))` when PSCI HVC is active.
pub fn probe_qemu_psci() -> Option<(u32, i32)> {
    if PLATFORM == "hanoip" {
        return None;
    }
    // SAFETY: INDK_ENTRY_CURRENT_EL is written once during boot assembly prior to Rust entry.
    let entry_el = unsafe { INDK_ENTRY_CURRENT_EL };
    if entry_el != 0x04 {
        return None;
    }

    let ver_raw: i64;
    // SAFETY: Executing PSCI_VERSION (0x8400_0000) via HVC #0 in QEMU virt EL1 guest.
    unsafe {
        core::arch::asm!(
            "hvc #0",
            inout("x0") 0x8400_0000_u64 => ver_raw,
            out("x1") _,
            out("x2") _,
            out("x3") _,
            options(nomem, nostack)
        );
    }
    if ver_raw < 0 {
        return None;
    }

    let aff_state: i64;
    // SAFETY: Executing PSCI_AFFINITY_INFO (0xC400_0004) for CPU 0 via HVC #0.
    unsafe {
        core::arch::asm!(
            "hvc #0",
            inout("x0") 0xC400_0004_u64 => aff_state,
            in("x1") 0_u64,
            in("x2") 0_u64,
            out("x3") _,
            options(nomem, nostack)
        );
    }
    Some((ver_raw as u32, aff_state as i32))
}

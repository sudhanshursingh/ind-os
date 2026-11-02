//! ARM64 Architectural Subsystem for IndK
//! Implements exception handling context and global assembly inclusion.

use core::arch::global_asm;

pub mod cpu;
pub mod errata;
pub use cpu::{CpuFeatures, GranuleSupport, PhysicalAddressRange, CpuImplementer, CpuPart};
pub use errata::{
    check_cortex_a55_2441007, check_cortex_a76_1286807,
    apply_bbm_tlbi_workaround_if_needed,
    apply_bbm_tlbi_workaround_broadcast,
    apply_bbm_tlbi_workaround_local,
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

const PLATFORM: &str = env!("INDK_PLATFORM");
static mut IN_EXCEPTION_REPORT: bool = false;

/// Early exception handler dispatched from vector table
#[no_mangle]
pub extern "C" fn handle_early_exception(ctx: &ExceptionContext) -> ! {
    if PLATFORM == "hanoip" {
        unsafe {
            crate::hal::platform::touch_controller_core::FAULT_COUNT =
                crate::hal::platform::touch_controller_core::FAULT_COUNT.wrapping_add(1);

            if !IN_EXCEPTION_REPORT {
                IN_EXCEPTION_REPORT = true;
                for &fb_addr in &[
                    crate::hal::platform::hanoip_display::HANOIP_SPLASH_FB_PRIMARY,
                    crate::hal::platform::hanoip_display::HANOIP_SPLASH_FB_SECONDARY,
                ] {
                    let mut painter = crate::hal::platform::hanoip_display::HardwareScreenPainter::new(fb_addr);
                    crate::hal::platform::hanoip_display::paint_diagnostic_hud(&mut painter);
                }
            }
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

        let pid = crate::task::SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);
        let name = crate::task::SCHEDULER.lock().current_process().map(|p| p.name).unwrap_or("unknown");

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
        let reschedule = crate::task::scheduler::SCHEDULER.lock().on_timer_tick();
        if reschedule {
            let pid = crate::task::scheduler::SCHEDULER.lock().current_process().map(|p| p.pid).unwrap_or(0);
            crate::log_info!("sched", "Time quantum expired for PID {}: preemptive context switch triggered", pid);
            crate::task::scheduler::SCHEDULER.lock().schedule_next(ctx);
        }
    }
}

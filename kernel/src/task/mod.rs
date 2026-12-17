//! Task and Process Management Subsystem for IndK (`M4` Complete)
//! Implements Process Control Blocks, User Contexts, Scheduler Coordination,
//! Idle Task `wfi` wait/wake, and Execution.

pub mod process;
pub mod scheduler;
pub mod manager;

pub use process::{
    IpcBlockState, KernelContext, Process, ProcessId, ProcessState, ReplyAuthority, UserContext,
};
pub use scheduler::{
    BlockScheduleOutcome, Priority, SchedHint, Scheduler, SCHEDULER, DEFAULT_TIME_QUANTUM_TICKS,
    MAX_PRIORITY_LEVELS,
};
pub(crate) use manager::{clone_fork_capabilities, spawn_process, spawn_process_configured};
pub use manager::{
    fork_process_cow, ProcessError, ProcessManager, TerminatedProcess, PROCESS_MANAGER,
};

use crate::sync::{LockRank, Spinlock};

/// Global holder for the currently active user process (SP-11 legacy / compatibility)
pub static CURRENT_PROCESS: Spinlock<Option<Process>> =
    Spinlock::new_ranked(None, LockRank::CurrentProcess, true);

/// Global holder for kernel continuation context across user execution
pub static mut KERNEL_SAVED_CONTEXT: KernelContext = KernelContext {
    x19: 0,
    x20: 0,
    x21: 0,
    x22: 0,
    x23: 0,
    x24: 0,
    x25: 0,
    x26: 0,
    x27: 0,
    x28: 0,
    x29: 0,
    x30: 0,
    sp: 0,
    _pad: [0; 3],
};

extern "C" {
    fn kernel_call_user(user_ctx: *const UserContext, kctx: *mut KernelContext) -> i32;
    fn kernel_return_from_user(kctx: *const KernelContext, exit_code: i32) -> !;
}

/// Executes a single user process in EL0 on the calling CPU and blocks until it yields or exits.
pub fn run_user_process(mut process: Process) -> i32 {
    process.state = ProcessState::Running;
    process.address_space.activate();

    let kctx_ptr = crate::arch::aarch64::percpu::current_kctx_ptr();

    let user_ctx_ptr = {
        let mut lock = CURRENT_PROCESS.lock_irqsave();
        *lock = Some(process);
        &lock.as_ref().unwrap().context as *const UserContext
    };

    // SAFETY: user_ctx_ptr points to valid UserContext with EL0t configuration and valid stack/PC.
    let exit_code = unsafe { kernel_call_user(user_ctx_ptr, kctx_ptr) };

    if let Some(ref mut proc) = *CURRENT_PROCESS.lock_irqsave() {
        proc.state = ProcessState::Exited(exit_code);
        proc.exit_code = Some(exit_code);
    }

    exit_code
}

/// Waits in kernel idle until a runnable process is dispatched into `ctx`,
/// or exits cleanly back to caller via `terminate_current_process(0)` when no processes remain.
pub fn wait_in_idle_and_dispatch(ctx: &mut UserContext) {
    let cpu = crate::arch::aarch64::percpu::current_cpu_id();
    SCHEDULER.lock_irqsave().record_idle_entry();

    loop {
        crate::mm::tlb::service_pending_local_shootdown(cpu);
        let now_ticks = crate::interrupts::get_ticks();
        {
            let mut sched = SCHEDULER.lock_irqsave();
            let _ = sched.expire_timeouts(now_ticks);
            if sched.dispatch_next_from_idle(ctx) {
                return;
            }
            if cpu > 0 {
                // Secondary CPUs return cleanly to `secondary_cpu_idle_loop` once neither
                // blocked nor ready processes remain to be serviced on this core.
                if !sched.has_blocked_processes() && !sched.has_queued_ready() {
                    drop(sched);
                    terminate_current_process(0);
                }
            } else if !sched.has_blocked_processes()
                && !sched.has_other_cpu_running(cpu)
                && !sched.has_queued_ready()
            {
                drop(sched);
                terminate_current_process(0);
            }
        }

        #[cfg(target_os = "none")]
        {
            if env!("INDK_PLATFORM") == "hanoip" {
                crate::hal::platform::qcom_watchdog::pet();
            }
            // SAFETY: No spinlocks are held here; EL1h IRQ vector wakes `wfi` cleanly on timer ticks/SGIs.
            unsafe {
                core::arch::asm!("msr daifclr, #2", "isb", "wfi", "msr daifset, #2", "isb", options(nostack));
            }
        }
        #[cfg(not(target_os = "none"))]
        terminate_current_process(-11);
    }
}

/// Dispatches ready EL0 processes onto a secondary CPU (`cpu_id > 0`) if available.
pub fn try_run_on_secondary_cpu(cpu_id: usize) -> bool {
    if cpu_id == 0 || cpu_id >= crate::smp::MAX_CPUS {
        return false;
    }

    let first_proc = {
        let mut sched = SCHEDULER.lock_irqsave();
        if sched.current_process().is_some() {
            return false;
        }
        sched.pick_first_for_cpu(cpu_id)
    };

    let Some(mut first_proc) = first_proc else {
        return false;
    };

    let old_ttbr0: u64;
    unsafe {
        core::arch::asm!("mrs {}, ttbr0_el1", out(reg) old_ttbr0, options(nomem, nostack));
    }

    first_proc.state = ProcessState::Running;
    first_proc.last_cpu = cpu_id as u8;
    first_proc.address_space.activate();

    let kctx_ptr = crate::arch::aarch64::percpu::current_kctx_ptr();
    let user_ctx_ptr = {
        let mut lock = SCHEDULER.lock_irqsave();
        lock.set_current(Some(first_proc));
        &lock.current_process().unwrap().context as *const UserContext
    };

    unsafe {
        kernel_call_user(user_ctx_ptr, kctx_ptr);
        core::arch::asm!(
            "dsb ishst",
            "msr ttbr0_el1, {}",
            "isb",
            in(reg) old_ttbr0,
            options(nostack)
        );
    }
    true
}

/// Secondary CPU idle and multicore dispatch loop entered after PSCI `CPU_ON` bring-up.
pub fn secondary_cpu_idle_loop(cpu_id: usize) -> ! {
    loop {
        crate::mm::tlb::service_pending_local_shootdown(cpu_id);
        if crate::smp::is_smp_sched_active() {
            if try_run_on_secondary_cpu(cpu_id) {
                continue;
            }
        }
        unsafe {
            core::arch::asm!("msr daifclr, #2", "isb", "wfi", options(nostack));
        }
    }
}

/// Starts the preemptive priority scheduler with all queued ready processes.
/// When SMP scheduling is active, pokes other online CPUs via hardware `Reschedule` SGI.
pub fn run_scheduler() -> (u64, u64, u64, u64) {
    let cpu = crate::arch::aarch64::percpu::current_cpu_id();
    let old_ttbr0: u64;
    let entry_daif: u64;
    // SAFETY: Capture current TTBR0 and DAIF state before activating user processes.
    unsafe {
        core::arch::asm!("mrs {}, ttbr0_el1", out(reg) old_ttbr0, options(nomem, nostack));
        core::arch::asm!("mrs {}, daif", out(reg) entry_daif, options(nomem, nostack));
    }

    let mut first_proc = loop {
        crate::mm::tlb::service_pending_local_shootdown(cpu);
        let done_or_proc = {
            let mut sched = SCHEDULER.lock_irqsave();
            let now_ticks = crate::interrupts::get_ticks();
            let _ = sched.expire_timeouts(now_ticks);
            if let Some(p) = sched.pick_first_for_cpu(cpu) {
                Ok(Some(p))
            } else if !sched.has_other_cpu_running(cpu)
                && !sched.has_blocked_processes()
                && !sched.has_queued_ready()
            {
                Ok(None)
            } else {
                Err(())
            }
        };
        match done_or_proc {
            Ok(Some(p)) => break p,
            Ok(None) => {
                crate::interrupts::restore_interrupts(entry_daif);
                return SCHEDULER.lock_irqsave().metrics();
            }
            Err(()) => {
                if env!("INDK_PLATFORM") == "hanoip" {
                    crate::hal::platform::qcom_watchdog::pet();
                }
                unsafe {
                    core::arch::asm!("msr daifclr, #2", "isb", "wfi", options(nostack));
                }
            }
        }
    };
    first_proc.state = ProcessState::Running;
    first_proc.last_cpu = cpu as u8;
    first_proc.address_space.activate();

    let kctx_ptr = crate::arch::aarch64::percpu::current_kctx_ptr();

    let user_ctx_ptr = {
        let mut lock = SCHEDULER.lock_irqsave();
        lock.set_current(Some(first_proc));
        &lock.current_process().unwrap().context as *const UserContext
    };

    if crate::smp::is_smp_sched_active() {
        let online = crate::smp::hw_online_cpu_mask();
        for c in 0..crate::smp::MAX_CPUS {
            if c != cpu && (online & (1u8 << c)) != 0 {
                crate::smp::ipi::send_hw_reschedule_ipi(cpu as u8, c as u8);
            }
        }
    }

    // SAFETY: user_ctx_ptr points to valid UserContext with EL0t configuration and valid stack/PC.
    unsafe {
        kernel_call_user(user_ctx_ptr, kctx_ptr);
    }

    // SAFETY: Restore original TTBR0 regime and DAIF interrupt mask state cleanly on return to EL1.
    unsafe {
        core::arch::asm!(
            "dsb ishst",
            "msr ttbr0_el1, {}",
            "isb",
            in(reg) old_ttbr0,
            options(nostack)
        );
    }
    crate::interrupts::restore_interrupts(entry_daif);

    SCHEDULER.lock_irqsave().metrics()
}

/// Exits current user process and returns back to the caller's `kernel_call_user` context on this CPU.
pub fn terminate_current_process(exit_code: i32) -> ! {
    // SAFETY: Per-CPU `kctx` contains verified callee-saved registers and stack from `kernel_call_user`.
    unsafe {
        let kctx_ptr = crate::arch::aarch64::percpu::current_kctx_ptr();
        kernel_return_from_user(kctx_ptr, exit_code);
    }
}

/// Handles a synchronous fault originating in lower EL (EL0).
pub fn handle_user_fault(ctx: &mut UserContext, exit_code: i32) {
    let outcome = SCHEDULER.lock_irqsave().exit_current(exit_code, ctx);
    match outcome {
        BlockScheduleOutcome::Switched => {}
        BlockScheduleOutcome::WaitIdle => wait_in_idle_and_dispatch(ctx),
        BlockScheduleOutcome::NoProcessesLeft => terminate_current_process(exit_code),
    }
}

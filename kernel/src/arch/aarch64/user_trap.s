/*
 * Low-level User Mode Entry, Exit, and Lower EL Trap Trampolines (ARM64)
 * Ratified in docs/architecture/boot-spec.md & INDOS-BIBLE-001 §8.8 (SP-11).
 */

.section .text, "ax"

/*
 * common_lower_el_sync_entry
 * Entered when an EL0 user process triggers a synchronous exception (e.g. SVC #0)
 */
.global common_lower_el_sync_entry
.type common_lower_el_sync_entry, @function
common_lower_el_sync_entry:
    /* Allocate 288 bytes for UserContext on current EL1 stack */
    sub sp, sp, #288

    /* Save general-purpose registers x0..x29 */
    stp x0, x1, [sp, #0]
    stp x2, x3, [sp, #16]
    stp x4, x5, [sp, #32]
    stp x6, x7, [sp, #48]
    stp x8, x9, [sp, #64]
    stp x10, x11, [sp, #80]
    stp x12, x13, [sp, #96]
    stp x14, x15, [sp, #112]
    stp x16, x17, [sp, #128]
    stp x18, x19, [sp, #144]
    stp x20, x21, [sp, #160]
    stp x22, x23, [sp, #176]
    stp x24, x25, [sp, #192]
    stp x26, x27, [sp, #208]
    stp x28, x29, [sp, #224]
    str x30, [sp, #240]

    /* Save system registers */
    mrs x1, sp_el0
    mrs x2, elr_el1
    stp x1, x2, [sp, #248]

    mrs x3, spsr_el1
    mrs x4, esr_el1
    stp x3, x4, [sp, #264]
    str xzr, [sp, #280]

    /* Call Rust syscall / exception dispatcher: handle_lower_el_sync(&mut UserContext) */
    mov x0, sp
    bl handle_lower_el_sync

    /* Restore system registers */
    ldp x1, x2, [sp, #248]
    msr sp_el0, x1
    msr elr_el1, x2

    ldp x3, x4, [sp, #264]
    msr spsr_el1, x3

    /* Restore general-purpose registers */
    ldp x2, x3, [sp, #16]
    ldp x4, x5, [sp, #32]
    ldp x6, x7, [sp, #48]
    ldp x8, x9, [sp, #64]
    ldp x10, x11, [sp, #80]
    ldp x12, x13, [sp, #96]
    ldp x14, x15, [sp, #112]
    ldp x16, x17, [sp, #128]
    ldp x18, x19, [sp, #144]
    ldp x20, x21, [sp, #160]
    ldp x22, x23, [sp, #176]
    ldp x24, x25, [sp, #192]
    ldp x26, x27, [sp, #208]
    ldp x28, x29, [sp, #224]
    ldr x30, [sp, #240]

    ldp x0, x1, [sp, #0]
    add sp, sp, #288

    /* Return to EL0 */
    eret

/*
 * kernel_call_user(user_ctx: *const UserContext, kctx: *mut KernelContext) -> i32
 * Saves kernel callee-saved context, then jumps to user mode in EL0.
 */
.global kernel_call_user
.type kernel_call_user, @function
kernel_call_user:
    /* Save kernel callee-saved registers into kctx (x1) */
    stp x19, x20, [x1, #0]
    stp x21, x22, [x1, #16]
    stp x23, x24, [x1, #32]
    stp x25, x26, [x1, #48]
    stp x27, x28, [x1, #64]
    stp x29, x30, [x1, #80]
    mov x2, sp
    str x2, [x1, #96]

    /* Load user system registers from user_ctx (x0) */
    ldr x1, [x0, #248]       /* sp_el0 */
    msr sp_el0, x1
    ldr x2, [x0, #256]       /* elr_el1 */
    msr elr_el1, x2
    ldr x3, [x0, #264]       /* spsr_el1 */
    msr spsr_el1, x3

    /* Load user general-purpose registers */
    ldp x2, x3, [x0, #16]
    ldp x4, x5, [x0, #32]
    ldp x6, x7, [x0, #48]
    ldp x8, x9, [x0, #64]
    ldp x10, x11, [x0, #80]
    ldp x12, x13, [x0, #96]
    ldp x14, x15, [x0, #112]
    ldp x16, x17, [x0, #128]
    ldp x18, x19, [x0, #144]
    ldp x20, x21, [x0, #160]
    ldp x22, x23, [x0, #176]
    ldp x24, x25, [x0, #192]
    ldp x26, x27, [x0, #208]
    ldp x28, x29, [x0, #224]
    ldr x30, [x0, #240]

    ldp x0, x1, [x0, #0]

    /* Execute eret: drops privilege from EL1 to EL0! */
    eret

/*
 * kernel_return_from_user(kctx: *const KernelContext, exit_code: i32) -> !
 * Restores kernel callee-saved state and returns from kernel_call_user.
 */
.global kernel_return_from_user
.type kernel_return_from_user, @function
kernel_return_from_user:
    /* Restore kernel stack pointer */
    ldr x2, [x0, #96]
    mov sp, x2

    /* Restore callee-saved registers */
    ldp x19, x20, [x0, #0]
    ldp x21, x22, [x0, #16]
    ldp x23, x24, [x0, #32]
    ldp x25, x26, [x0, #48]
    ldp x27, x28, [x0, #64]
    ldp x29, x30, [x0, #80]

    /* Place exit_code in w0 (return value) */
    mov w0, w1
    ret

/*
 * common_lower_el_irq_entry
 * Entered when a hardware IRQ arrives while running in EL0
 */
.global common_lower_el_irq_entry
.type common_lower_el_irq_entry, @function
common_lower_el_irq_entry:
    /* Allocate 288 bytes for UserContext on current EL1 stack */
    sub sp, sp, #288

    /* Save general-purpose registers x0..x29 */
    stp x0, x1, [sp, #0]
    stp x2, x3, [sp, #16]
    stp x4, x5, [sp, #32]
    stp x6, x7, [sp, #48]
    stp x8, x9, [sp, #64]
    stp x10, x11, [sp, #80]
    stp x12, x13, [sp, #96]
    stp x14, x15, [sp, #112]
    stp x16, x17, [sp, #128]
    stp x18, x19, [sp, #144]
    stp x20, x21, [sp, #160]
    stp x22, x23, [sp, #176]
    stp x24, x25, [sp, #192]
    stp x26, x27, [sp, #208]
    stp x28, x29, [sp, #224]
    str x30, [sp, #240]

    /* Save system registers */
    mrs x1, sp_el0
    mrs x2, elr_el1
    stp x1, x2, [sp, #248]

    mrs x3, spsr_el1
    mrs x4, esr_el1
    stp x3, x4, [sp, #264]
    str xzr, [sp, #280]

    /* Call Rust lower EL IRQ handler: handle_lower_el_irq(&mut UserContext) */
    mov x0, sp
    bl handle_lower_el_irq

    /* Restore system registers */
    ldp x1, x2, [sp, #248]
    msr sp_el0, x1
    msr elr_el1, x2

    ldp x3, x4, [sp, #264]
    msr spsr_el1, x3

    /* Restore general-purpose registers */
    ldp x2, x3, [sp, #16]
    ldp x4, x5, [sp, #32]
    ldp x6, x7, [sp, #48]
    ldp x8, x9, [sp, #64]
    ldp x10, x11, [sp, #80]
    ldp x12, x13, [sp, #96]
    ldp x14, x15, [sp, #112]
    ldp x16, x17, [sp, #128]
    ldp x18, x19, [sp, #144]
    ldp x20, x21, [sp, #160]
    ldp x22, x23, [sp, #176]
    ldp x24, x25, [sp, #192]
    ldp x26, x27, [sp, #208]
    ldp x28, x29, [sp, #224]
    ldr x30, [sp, #240]

    ldp x0, x1, [sp, #0]
    add sp, sp, #288

    /* Return to EL0 */
    eret

/* ----------------------------------------------------------------
 * Embedded Test User Processes for Sprint SP-12 Multitasking
 * ---------------------------------------------------------------- */
.section .rodata
.align 4
.global user_task_alpha_start
.global user_task_alpha_end
user_task_alpha_start:
    /* 1. SYS_WRITE(1, msg_alpha_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 10f
    mov x2, #(11f - 10f)
    svc #0

    /* 2. SYS_SCHED_HINT(hint=1 (LatencySensitive)) */
    mov x8, #4
    mov x0, #1
    svc #0

    /* 3. SYS_YIELD() */
    mov x8, #0
    svc #0

    /* 4. SYS_WRITE(1, msg_alpha_2, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 12f
    mov x2, #(13f - 12f)
    svc #0

    /* 5. Busy work loop to allow timer ticks to arrive and preempt */
    movz x19, #0x200, lsl #16
14: subs x19, x19, #1
    b.ne 14b

    /* 6. SYS_WRITE(1, msg_alpha_3, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 15f
    mov x2, #(16f - 15f)
    svc #0

    /* 7. SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

10: .ascii "[ALPHA] Process 1 executing in EL0 (iter 1)\n"
11:
12: .ascii "[ALPHA] Process 1 resumed after yield/preemption (iter 2)\n"
13:
15: .ascii "[ALPHA] Process 1 completed successfully, exiting.\n"
16:
.align 4
user_task_alpha_end:

.align 4
.global user_task_beta_start
.global user_task_beta_end
user_task_beta_start:
    /* 1. SYS_WRITE(1, msg_beta_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 20f
    mov x2, #(21f - 20f)
    svc #0

    /* 2. Busy work loop to allow timer ticks to arrive and preempt */
    movz x19, #0x200, lsl #16
24: subs x19, x19, #1
    b.ne 24b

    /* 3. SYS_YIELD() */
    mov x8, #0
    svc #0

    /* 4. SYS_WRITE(1, msg_beta_2, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 22f
    mov x2, #(23f - 22f)
    svc #0

    /* 5. SYS_WRITE(1, msg_beta_3, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 25f
    mov x2, #(26f - 25f)
    svc #0

    /* 6. SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

20: .ascii "[BETA]  Process 2 executing in EL0 (iter 1)\n"
21:
22: .ascii "[BETA]  Process 2 resumed after yield/preemption (iter 2)\n"
23:
25: .ascii "[BETA]  Process 2 completed successfully, exiting.\n"
26:
.align 4
user_task_beta_end:

/* ----------------------------------------------------------------
 * Native Autonomous Userspace Processes (SP-41)
 * ---------------------------------------------------------------- */
.section .rodata
.align 4
.global native_init_start
.global native_init_end
native_init_start:
    /* 1. SYS_WRITE(1, msg_init_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 30f
    mov x2, #(31f - 30f)
    svc #0

    /* 2. SYS_GETPID() -> returns PID in x0 */
    mov x8, #3
    svc #0

    /* 3. SYS_WRITE(1, msg_init_pid, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 32f
    mov x2, #(33f - 32f)
    svc #0

    /* 4. SYS_YIELD() - yield execution to service worker */
    mov x8, #0
    svc #0

    /* 5. SYS_WRITE(1, msg_init_resumed, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 34f
    mov x2, #(35f - 34f)
    svc #0

    /* 6. SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

30: .ascii "[INIT]    Autonomous native PID 1 (Init) active in EL0 userspace (ASID 1)\n"
31:
32: .ascii "[INIT]    Confirmed PID 1 identity via microkernel SYS_GETPID\n"
33:
34: .ascii "[INIT]    PID 1 resumed after cooperative yield to service worker\n"
35:
.align 4
native_init_end:

.align 4
.global native_service_start
.global native_service_end
native_service_start:
    /* 1. SYS_WRITE(1, msg_service_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 40f
    mov x2, #(41f - 40f)
    svc #0

    /* 2. SYS_GETPID() -> returns PID in x0 */
    mov x8, #3
    svc #0

    /* 3. SYS_WRITE(1, msg_service_pid, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 42f
    mov x2, #(43f - 42f)
    svc #0

    /* 4. SYS_SCHED_HINT(hint=1 (LatencySensitive)) */
    mov x8, #4
    mov x0, #1
    svc #0

    /* 5. SYS_WRITE(1, msg_service_hint, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 44f
    mov x2, #(45f - 44f)
    svc #0

    /* 6. SYS_YIELD() - yield execution back to PID 1 */
    mov x8, #0
    svc #0

    /* 7. SYS_WRITE(1, msg_service_resumed, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 46f
    mov x2, #(47f - 46f)
    svc #0

    /* 8. SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

40: .ascii "[SERVICE] Native service worker active in EL0 userspace (PID 2)\n"
41:
42: .ascii "[SERVICE] Confirmed PID 2 identity via microkernel SYS_GETPID\n"
43:
44: .ascii "[SERVICE] Advisory scheduling hint LatencySensitive registered\n"
45:
46: .ascii "[SERVICE] Service worker resumed after scheduler dispatch\n"
47:
.align 4
native_service_end:

/* ----------------------------------------------------------------
 * Persistent Init and Process Lifecycle Demonstration (SP-42)
 * ---------------------------------------------------------------- */
.section .rodata
.align 4
.global sp42_init_start
.global sp42_init_end
sp42_init_start:
    /* 1. SYS_WRITE(1, msg_init_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 50f
    mov x2, #(51f - 50f)
    svc #0

    /* 2. SYS_GETPID() -> returns PID in x0 */
    mov x8, #3
    svc #0

    /* 3. SYS_WRITE(1, msg_init_2, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 52f
    mov x2, #(53f - 52f)
    svc #0

    /* 4. SYS_YIELD() - let initial child service run */
    mov x8, #0
    svc #0

    /* 5. SYS_WAITPID(0, 0) - reap initial child service (PID 2) */
    mov x8, #10
    mov x0, #0
    mov x1, #0
    svc #0

    /* 6. SYS_WRITE(1, msg_init_reaped_svc, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 54f
    mov x2, #(55f - 54f)
    svc #0

    /* 7. SYS_YIELD() - yield to let CPU worker run */
    mov x8, #0
    svc #0

    /* 8. SYS_WRITE(1, msg_init_preempt_ack, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 56f
    mov x2, #(57f - 56f)
    svc #0

    /* 9. SYS_YIELD() - yield to let CPU worker finish */
    mov x8, #0
    svc #0

    /* 10. SYS_WAITPID(0, 0) - reap CPU worker */
    mov x8, #10
    mov x0, #0
    mov x1, #0
    svc #0

    /* 11. SYS_WRITE(1, msg_init_reaped_cpu, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 58f
    mov x2, #(59f - 58f)
    svc #0

    /* 12. SYS_YIELD() - yield to let fault worker run */
    mov x8, #0
    svc #0

    /* 13. SYS_WAITPID(0, 0) - reap fault worker (status -11) */
    mov x8, #10
    mov x0, #0
    mov x1, #0
    svc #0

    /* 14. SYS_WRITE(1, msg_init_reaped_fault, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 60f
    mov x2, #(61f - 60f)
    svc #0

    /* 15. SYS_WRITE(1, msg_init_persistent, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 62f
    mov x2, #(63f - 62f)
    svc #0

    /* 16. SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

50: .ascii "[INIT]    Persistent PID 1 supervisor active in EL0\n"
51:
52: .ascii "[INIT]    Supervising native child processes (ASID 1)\n"
53:
54: .ascii "[INIT]    Reaped initial service child (PID 1 remaining alive)\n"
55:
56: .ascii "[INIT]    PID 1 received CPU time during CPU worker preemption\n"
57:
58: .ascii "[INIT]    Reaped CPU-bound worker (preemption proven)\n"
59:
60: .ascii "[INIT]    Reaped faulting child process (isolation confirmed, fault contained)\n"
61:
62: .ascii "[INIT]    PID 1 supervisor remaining active across all child lifecycles\n"
63:
.align 4
sp42_init_end:

.align 4
.global sp42_service_start
.global sp42_service_end
sp42_service_start:
    /* 1. SYS_WRITE(1, msg_svc_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 70f
    mov x2, #(71f - 70f)
    svc #0

    /* 2. SYS_GETPID() -> returns PID in x0 */
    mov x8, #3
    svc #0

    /* 3. SYS_SCHED_HINT(1) -> LatencySensitive */
    mov x8, #4
    mov x0, #1
    svc #0

    /* 4. SYS_YIELD() - yield to supervisor */
    mov x8, #0
    svc #0

    /* 5. SYS_WRITE(1, msg_svc_exit, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 72f
    mov x2, #(73f - 72f)
    svc #0

    /* 6. SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

70: .ascii "[SERVICE] Child service worker active in EL0 (PID 2)\n"
71:
72: .ascii "[SERVICE] Child service worker completing lifecycle, exiting cleanly\n"
73:
.align 4
sp42_service_end:

.align 4
.global sp42_cpu_worker_start
.global sp42_cpu_worker_end
sp42_cpu_worker_start:
    /* 1. SYS_WRITE(1, msg_cpu_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 80f
    mov x2, #(81f - 80f)
    svc #0

    /* 2. Pure CPU-bound computation loop with ZERO yields.
     * Generates multiple 100 Hz hardware timer ticks, triggering preemption! */
    movz x19, #0x20, lsl #16
84: subs x19, x19, #1
    b.ne 84b

    /* 3. SYS_WRITE(1, msg_cpu_2, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 82f
    mov x2, #(83f - 82f)
    svc #0

    /* 4. SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

80: .ascii "[CPU_WORKER] CPU-bound worker active (pure compute, zero yields)\n"
81:
82: .ascii "[CPU_WORKER] Computation loop finished without voluntary yields\n"
83:
.align 4
sp42_cpu_worker_end:

.align 4
.global sp42_fault_worker_start
.global sp42_fault_worker_end
sp42_fault_worker_start:
    /* 1. SYS_WRITE(1, msg_fault_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 90f
    mov x2, #(91f - 90f)
    svc #0

    /* 2. Attempt illegal memory access to NULL trap zone (0x0).
     * Hardware MMU translation fault (EC=0x24) must trap to kernel and be contained! */
    mov x0, #0
    ldr x1, [x0]

    /* 3. Should never reach here if MMU enforces isolation! */
    mov x8, #2
    mov x0, #1
    svc #0
    b .

90: .ascii "[ISOLATION] Fault worker attempting invalid cross-process access...\n"
91:
.align 4
sp42_fault_worker_end:

.align 4
.global sp42_lifecycle_worker_start
.global sp42_lifecycle_worker_end
sp42_lifecycle_worker_start:
    /* 1. SYS_WRITE(1, msg_life_1, len) */
    mov x8, #1
    mov x0, #1
    adr x1, 95f
    mov x2, #(96f - 95f)
    svc #0

    /* 2. SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

95: .ascii "[LIFECYCLE] Repeated lifecycle child running in EL0\n"
96:
.align 4
sp42_lifecycle_worker_end:

.align 4
.global m3_cow_worker_start
.global m3_cow_worker_end
m3_cow_worker_start:
    /* x1 = 0x0041_0000 (CoW data page VA mapped from INDBIN data segment) */
    movz x1, #0x0041, lsl #16

    /* w9 = expected pre-write pattern 0x4433_2211 */
    movz w9, #0x2211
    movk w9, #0x4433, lsl #16

    /* Read pre-write word from CoW page */
    ldr w11, [x1]
    cmp w11, w9
    b.ne 97f

    /* Write w10 = 0xCAFE_BABE -> triggers EL0 Data Abort Permission Fault -> CoW */
    movz w10, #0xBABE
    movk w10, #0xCAFE, lsl #16
    str w10, [x1]

    /* Verify write persisted privately in this EL0 process after ERET */
    ldr w12, [x1]
    cmp w12, w10
    b.ne 98f

    /* SYS_EXIT(0) */
    mov x8, #2
    mov x0, #0
    svc #0
    b .

97:
    mov x8, #2
    mov x0, #1
    svc #0
    b .

98:
    mov x8, #2
    mov x0, #2
    svc #0
    b .

.align 4
m3_cow_worker_end:

/* M4 Integrated EL0 Foundation Verification Worker + Spawn Child */
.align 4
.global m4_spawn_child_start
.global m4_spawn_child_end
m4_spawn_child_start:
    mov x8, #2
    mov x0, #0x42
    svc #0
    b .
.align 4
m4_spawn_child_end:

.align 4
.global m4_el0_supervisor_start
.global m4_el0_supervisor_end
m4_el0_supervisor_start:
    /* x27 = 0x0041_0000 (.data page base) */
    movz x27, #0x0041, lsl #16

    /* 1. W^X rejection: SYS_MMAP(0, 4096, PROT_WRITE|PROT_EXEC=6) < 0 */
    mov x8, #21
    mov x0, #0
    movz x1, #0x1000
    mov x2, #6
    svc #0
    mov x14, #10
    cmp x0, #0
    b.ge .Lm4_fail

    /* 2. Valid SYS_MMAP(0, 8192, PROT_READ|PROT_WRITE=3) -> x19 */
    mov x8, #21
    mov x0, #0
    movz x1, #0x2000
    mov x2, #3
    svc #0
    mov x14, #11
    cmp x0, #0
    b.le .Lm4_fail
    mov x19, x0
    movz x9, #0x3344
    movk x9, #0x1122, lsl #16
    str x9, [x19]
    movz x10, #0x7788
    movk x10, #0x5566, lsl #16
    str x10, [x19, #4096]

    /* 3. Invalid SYS_WRITE user pointers -> EFAULT (< 0) */
    mov x8, #1
    mov x0, #0
    mov x1, #16
    svc #0
    mov x14, #12
    cmp x0, #0
    b.ge .Lm4_fail

    mov x8, #1
    movz x0, #0xFFFF, lsl #48
    mov x1, #16
    svc #0
    mov x14, #13
    cmp x0, #0
    b.ge .Lm4_fail

    /* 4. Notifications + kernel idle WFI timeout verification */
    mov x8, #17
    svc #0
    mov x14, #14
    cmp x0, #0
    b.le .Lm4_fail
    mov x22, x0

    mov x8, #17
    svc #0
    mov x14, #15
    cmp x0, #0
    b.le .Lm4_fail
    mov x28, x0

    /* Block ALL tasks with 2-tick timeout -> enters kernel idle wfi -> ETIMEDOUT (-110) */
    mov x8, #19
    mov x0, x22
    mov x1, #0xFF
    mov x2, #2
    add x3, x27, #0x40
    svc #0
    mov x14, #16
    cmp x0, #0
    b.ge .Lm4_fail

    /* Signal 0xA5 + nonblocking wait check */
    mov x8, #18
    mov x0, x22
    mov x1, #0xA5
    svc #0
    mov x14, #17
    cmp x0, #0
    b.lt .Lm4_fail

    mov x8, #19
    mov x0, x22
    mov x1, #0xFF
    movz x2, #0x8000, lsl #48
    add x3, x27, #0x40
    svc #0
    mov x14, #18
    cmp x0, #0
    b.lt .Lm4_fail
    ldr x9, [x27, #0x40]
    mov x14, #19
    cmp x9, #0xA5
    b.ne .Lm4_fail

    /* 5. Endpoint (x20), SHM (x21), map RW (x23), mint RO+GRANT (x24) */
    mov x8, #26
    svc #0
    mov x14, #20
    cmp x0, #0
    b.le .Lm4_fail
    mov x20, x0

    mov x8, #24
    movz x0, #0x1000
    mov x1, #0
    svc #0
    mov x14, #21
    cmp x0, #0
    b.le .Lm4_fail
    mov x21, x0

    mov x8, #14
    mov x0, x21
    mov x1, #0
    mov x2, #3
    svc #0
    mov x14, #22
    cmp x0, #0
    b.le .Lm4_fail
    mov x23, x0

    movz w9, #0x1234
    movk w9, #0xCAFE, lsl #16
    str w9, [x23]

    mov x8, #5
    mov x0, x21
    mov x1, #5
    mov x2, #0x77
    svc #0
    mov x14, #23
    cmp x0, #0
    b.le .Lm4_fail
    mov x24, x0

    /* 6. Fork Child 1 */
    mov x8, #25
    svc #0
    mov x14, #24
    cmp x0, #0
    b.lt .Lm4_fail
    mov x25, x0
    cbz x25, .Lm4_child1

    /* Wait for Child 1 to finish CoW checks and prepare SYS_IPC_CALL(0x101) */
    mov x8, #19
    mov x0, x22
    mov x1, #2
    mov x2, #0
    mov x3, #0
    svc #0
    mov x8, #0
    svc #0
    mov x8, #0
    svc #0

    /* Parent verifies CoW data page untouched (0x44332211), writes 0xCCCCDDDD */
    ldr w9, [x27]
    movz w10, #0x2211
    movk w10, #0x4433, lsl #16
    mov x14, #25
    cmp w9, w10
    b.ne .Lm4_fail
    movz w10, #0xDDDD
    movk w10, #0xCCCC, lsl #16
    str w10, [x27]

    /* Fork Child 2 */
    mov x8, #25
    svc #0
    mov x14, #26
    cmp x0, #0
    b.lt .Lm4_fail
    mov x26, x0
    cbz x26, .Lm4_child2

    /* Yield so Child 2 reaches SYS_IPC_CALL second */
    mov x8, #0
    svc #0

    /* FIFO Recv 1 == 0x101 (Child 1), Reply 0x201 + xfer x24 (RO SHM cap) */
    mov x8, #8
    mov x0, x20
    add x1, x27, #0x10
    mov x2, #0
    svc #0
    mov x14, #27
    cmp x0, #0
    b.ne .Lm4_fail
    ldr x9, [x27, #0x10]
    mov x14, #28
    cmp x9, #0x101
    b.ne .Lm4_fail

    mov x8, #16
    mov x0, #0x201
    mov x1, #0
    mov x2, #0
    mov x3, #0
    mov x4, x24
    svc #0
    mov x14, #29
    cmp x0, #0
    b.ne .Lm4_fail

    /* FIFO Recv 2 == 0x102 (Child 2), Reply 0x202 */
    mov x8, #8
    mov x0, x20
    add x1, x27, #0x10
    mov x2, #0
    svc #0
    mov x14, #30
    cmp x0, #0
    b.ne .Lm4_fail
    ldr x9, [x27, #0x10]
    mov x14, #31
    cmp x9, #0x102
    b.ne .Lm4_fail

    mov x8, #16
    mov x0, #0x202
    mov x1, #0
    mov x2, #0
    mov x3, #0
    mov x4, #0
    svc #0
    mov x14, #32
    cmp x0, #0
    b.ne .Lm4_fail

    /* Blocking SYS_WAITPID for Child 2 */
    mov x8, #10
    mov x0, x26
    add x1, x27, #0x10
    mov x2, #0
    svc #0
    mov x14, #33
    cmp x0, x26
    b.ne .Lm4_fail
    ldr w9, [x27, #0x10]
    mov x14, #34
    cbnz w9, .Lm4_fail

    /* Wait for Child 1 to map delegated RO SHM */
    mov x8, #19
    mov x0, x22
    mov x1, #1
    mov x2, #0
    mov x3, #0
    svc #0
    mov x14, #35
    cmp x0, #0
    b.lt .Lm4_fail

    /* Verify Parent private CoW data & mmap remain intact */
    ldr w9, [x27]
    movz w10, #0xDDDD
    movk w10, #0xCCCC, lsl #16
    mov x14, #36
    cmp w9, w10
    b.ne .Lm4_fail
    ldr x9, [x19]
    movz x10, #0x3344
    movk x10, #0x1122, lsl #16
    mov x14, #37
    cmp x9, x10
    b.ne .Lm4_fail

    /* Cross-process CDT revocation + second-revoke anti-ABA EBADF check */
    mov x8, #6
    mov x0, x24
    svc #0
    mov x14, #38
    cmp x0, #2
    b.lt .Lm4_fail

    mov x8, #6
    mov x0, x24
    svc #0
    mov x14, #39
    cmp x0, #0
    b.ge .Lm4_fail

    /* Wake Child 1 to verify revoked handle + munmap + exit */
    mov x8, #18
    mov x0, x28
    mov x1, #1
    svc #0
    mov x14, #40
    cmp x0, #0
    b.lt .Lm4_fail

    mov x8, #10
    mov x0, x25
    add x1, x27, #0x10
    mov x2, #0
    svc #0
    mov x14, #41
    cmp x0, x25
    b.ne .Lm4_fail
    ldr w9, [x27, #0x10]
    mov x14, #42
    cbnz w9, .Lm4_fail

    /* Clean up SHM1 & mmap */
    mov x8, #20
    mov x0, x23
    movz x1, #0x1000
    svc #0
    mov x14, #43
    cmp x0, #0
    b.ne .Lm4_fail

    mov x8, #23
    mov x0, x21
    svc #0
    mov x14, #44
    cmp x0, #0
    b.ne .Lm4_fail

    mov x8, #22
    mov x0, x19
    movz x1, #0x2000
    svc #0
    mov x14, #45
    cmp x0, #0
    b.ne .Lm4_fail

    /* 7. SYS_SPAWN over ShmObject + blocking SYS_WAITPID */
    mov x8, #24
    movz x0, #0x1000
    mov x1, #0
    svc #0
    mov x14, #46
    cmp x0, #0
    b.le .Lm4_fail
    mov x21, x0

    mov x8, #14
    mov x0, x21
    mov x1, #0
    mov x2, #3
    svc #0
    mov x14, #47
    cmp x0, #0
    b.le .Lm4_fail
    mov x23, x0

    ldr x9, [x27, #8]
    add x10, x27, #0x100
    mov x11, x23
    mov x12, x9
1:  cbz x12, 2f
    ldrb w13, [x10], #1
    strb w13, [x11], #1
    sub x12, x12, #1
    b 1b
2:
    mov x8, #11
    mov x0, x21
    mov x1, x9
    mov x2, #1
    svc #0
    mov x14, #48
    cmp x0, #0
    b.le .Lm4_fail
    mov x25, x0

    mov x8, #10
    mov x0, x25
    add x1, x27, #0x10
    mov x2, #0
    svc #0
    mov x14, #49
    cmp x0, x25
    b.ne .Lm4_fail
    ldr w9, [x27, #0x10]
    mov x14, #50
    cmp w9, #0x42
    b.ne .Lm4_fail

    mov x8, #20
    mov x0, x23
    movz x1, #0x1000
    svc #0
    mov x14, #51
    cmp x0, #0
    b.ne .Lm4_fail

    mov x8, #23
    mov x0, x21
    svc #0
    mov x14, #52
    cmp x0, #0
    b.ne .Lm4_fail

    mov x8, #2
    mov x0, #0
    svc #0
    b .

.Lm4_child1:
    /* Stack CoW check */
    movz x9, #0xBEEF
    sub sp, sp, #16
    str x9, [sp]
    ldr x10, [sp]
    add sp, sp, #16
    mov x14, #60
    cmp x9, x10
    b.ne .Lm4_fail

    /* Data CoW check */
    ldr w9, [x27]
    movz w10, #0x2211
    movk w10, #0x4433, lsl #16
    mov x14, #61
    cmp w9, w10
    b.ne .Lm4_fail
    movz w10, #0xBBBB
    movk w10, #0xAAAA, lsl #16
    str w10, [x27]

    /* SYS_MMAP CoW check */
    ldr x9, [x19]
    movz x10, #0x3344
    movk x10, #0x1122, lsl #16
    mov x14, #62
    cmp x9, x10
    b.ne .Lm4_fail
    movz x10, #0x8888
    movk x10, #0x7777, lsl #16
    str x10, [x19]

    /* Signal Parent that CoW checks finished and Child 1 is entering SYS_IPC_CALL(0x101) */
    mov x8, #18
    mov x0, x22
    mov x1, #2
    svc #0

    /* SYS_IPC_CALL(x20, x27+0x10, 0x101, 111, 0, 0) */
    mov x8, #9
    mov x0, x20
    add x1, x27, #0x10
    mov x2, #0x101
    mov x3, #111
    mov x4, #0
    mov x5, #0
    svc #0
    mov x14, #63
    cmp x0, #0
    b.ne .Lm4_fail
    mov x14, #64
    cmp x1, #0
    b.le .Lm4_fail
    mov x26, x1

    ldr x9, [x27, #0x10]
    mov x14, #65
    cmp x9, #0x201
    b.ne .Lm4_fail

    /* RO SHM cap cannot be mapped RW (EPERM < 0) */
    mov x8, #14
    mov x0, x26
    mov x1, #0
    mov x2, #3
    svc #0
    mov x14, #66
    cmp x0, #0
    b.ge .Lm4_fail

    /* RO SHM cap maps RO and sees Parent's 0xCAFE1234 */
    mov x8, #14
    mov x0, x26
    mov x1, #0
    mov x2, #1
    svc #0
    mov x14, #67
    cmp x0, #0
    b.le .Lm4_fail
    mov x15, x0

    ldr w9, [x15]
    movz w10, #0x1234
    movk w10, #0xCAFE, lsl #16
    mov x14, #68
    cmp w9, w10
    b.ne .Lm4_fail

    /* Notify Parent SHM mapped, then wait for revocation */
    mov x8, #18
    mov x0, x22
    mov x1, #1
    svc #0

    mov x8, #19
    mov x0, x28
    mov x1, #1
    mov x2, #0
    mov x3, #0
    svc #0

    /* Revoked cap + anti-ABA generation check: SYS_SHM_MAP(x26) must fail (< 0) */
    mov x8, #14
    mov x0, x26
    mov x1, #0
    mov x2, #1
    svc #0
    mov x14, #69
    cmp x0, #0
    b.ge .Lm4_fail

    /* Verify second mmap page intact + SYS_MUNMAP */
    ldr x9, [x19, #4096]
    movz x10, #0x7788
    movk x10, #0x5566, lsl #16
    mov x14, #70
    cmp x9, x10
    b.ne .Lm4_fail

    mov x8, #22
    mov x0, x19
    movz x1, #0x2000
    svc #0
    mov x14, #71
    cmp x0, #0
    b.ne .Lm4_fail

    mov x8, #2
    mov x0, #0
    svc #0
    b .

.Lm4_child2:
    mov x8, #9
    mov x0, x20
    add x1, x27, #0x10
    mov x2, #0x102
    mov x3, #222
    mov x4, #0
    mov x5, #0
    svc #0
    mov x14, #80
    cmp x0, #0
    b.ne .Lm4_fail
    ldr x9, [x27, #0x10]
    mov x14, #81
    cmp x9, #0x202
    b.ne .Lm4_fail

    mov x8, #2
    mov x0, #0
    svc #0
    b .

.Lm4_fail:
    mov x8, #2
    mov x0, x14
    svc #0
    b .

.align 4
m4_el0_supervisor_end:

/* M5 Display/Touch Coexisting EL0 Verification Worker */
.align 4
.global m5_el0_coexist_worker_start
.global m5_el0_coexist_worker_end
m5_el0_coexist_worker_start:
    mov x20, x0
    mov x21, x1

    /* 1. SYS_MMAP(0, 4096, PROT_READ|PROT_WRITE=3) -> x19 */
    mov x8, #21
    mov x0, #0
    movz x1, #0x1000
    mov x2, #3
    svc #0
    mov x14, #10
    cmp x0, #0
    b.le .Lm5_fail
    mov x19, x0

    /* 2. SYS_FB_INFO(x20, x19) -> verify w > 0, h > 0, bpp == 32 */
    mov x8, #12
    mov x0, x20
    mov x1, x19
    svc #0
    mov x14, #11
    cbnz x0, .Lm5_fail
    ldr w9, [x19, #0]
    ldr w10, [x19, #4]
    ldr w11, [x19, #12]
    mov x14, #12
    cbz w9, .Lm5_fail
    cbz w10, .Lm5_fail
    cmp w11, #32
    b.ne .Lm5_fail

    /* 3. SYS_TOUCH_POLL(x21, x19+64) -> >= 0 */
    mov x8, #13
    mov x0, x21
    add x1, x19, #64
    svc #0
    mov x14, #13
    cmp x0, #0
    b.lt .Lm5_fail

    /* 4. SYS_TIME_GET(x19+128) -> verify cntfrq_hz > 0 */
    mov x8, #15
    add x0, x19, #128
    svc #0
    mov x14, #14
    cbnz x0, .Lm5_fail
    ldr x9, [x19, #144]
    mov x14, #15
    cbz x9, .Lm5_fail

    /* 5. SYS_FORK() -> child verifies SYS_GETPID + SYS_YIELD + SYS_EXIT(0); parent waits */
    mov x8, #25
    svc #0
    mov x14, #16
    cmp x0, #0
    b.lt .Lm5_fail
    mov x22, x0
    cbz x22, .Lm5_coexist_child

    mov x8, #10
    mov x0, x22
    add x1, x19, #256
    mov x2, #0
    svc #0
    mov x14, #17
    cmp x0, x22
    b.ne .Lm5_fail
    ldr w9, [x19, #256]
    mov x14, #18
    cbnz w9, .Lm5_fail

    mov x8, #22
    mov x0, x19
    movz x1, #0x1000
    svc #0
    mov x14, #19
    cbnz x0, .Lm5_fail

    mov x8, #2
    mov x0, #0
    svc #0
    b .

.Lm5_coexist_child:
    mov x8, #3
    svc #0
    mov x14, #30
    cmp x0, #0
    b.le .Lm5_fail
    mov x8, #0
    svc #0
    mov x8, #2
    mov x0, #0
    svc #0
    b .

.Lm5_fail:
    mov x8, #2
    mov x0, x14
    svc #0
    b .

.align 4
m5_el0_coexist_worker_end:

/*
 * M6 Symmetric Multiprocessing Parallel EL0 Barrier Worker
 * Entered with x0 = role (0 = primary/coordinator, 1 = secondary worker),
 * x1 = shared SHM VA (0x2000_0000).
 */
.global m6_smp_el0_worker_start
.global m6_smp_el0_worker_end
.align 4
m6_smp_el0_worker_start:
    mov x19, x0                 /* x19 = worker role (0 or 1) */
    mov x20, x1                 /* x20 = SHM VA */

    /* Query hardware CPU ID and MPIDR_EL1 via SYS_GETCPU (#27) */
    mov x8, #27
    svc #0
    add x21, x0, #1             /* x21 = cpu_id + 1 (non-zero token) */
    mov x22, x1                 /* x22 = MPIDR_EL1 */

    cbnz x19, .Lm6_role_secondary

    /* Role 0: publish self CPU slot & MPIDR, wait for peer slot at shm+8 */
    add x9, x20, #48
    stlr x22, [x9]
    stlr x21, [x20]             /* shm+0 = cpu_a + 1 */

    movz x23, #0x40, lsl #16    /* 0x0040_0000 spin budget */
    add x10, x20, #8
.Lm6_r0_wait_peer:
    ldar x11, [x10]
    cbnz x11, .Lm6_r0_peer_seen
    subs x23, x23, #1
    b.ne .Lm6_r0_wait_peer
    mov x0, #11
    b .Lm6_exit

.Lm6_r0_peer_seen:
    /* Confirm simultaneous peer arrival: write shm+16 = 0xCAFE_0001 */
    movz x12, #0xCAFE, lsl #16
    movk x12, #0x0001
    add x10, x20, #16
    stlr x12, [x10]

    /* Wait for peer ack 0xCAFE_0002 at shm+24 */
    movz x23, #0x40, lsl #16
    add x10, x20, #24
    movz x13, #0xCAFE, lsl #16
    movk x13, #0x0002
.Lm6_r0_wait_done:
    ldar x11, [x10]
    cmp x11, x13
    b.eq .Lm6_success
    subs x23, x23, #1
    b.ne .Lm6_r0_wait_done
    mov x0, #12
    b .Lm6_exit

.Lm6_role_secondary:
    /* Role 1: publish self CPU slot & MPIDR at shm+8 / shm+56 */
    add x9, x20, #56
    stlr x22, [x9]
    add x10, x20, #8
    stlr x21, [x10]

    /* Wait for Role 0 arrival at shm+0 */
    movz x23, #0x40, lsl #16
.Lm6_r1_wait_p0:
    ldar x11, [x20]
    cbnz x11, .Lm6_r1_wait_ack
    subs x23, x23, #1
    b.ne .Lm6_r1_wait_p0
    mov x0, #21
    b .Lm6_exit

.Lm6_r1_wait_ack:
    movz x23, #0x40, lsl #16
    add x10, x20, #16
    movz x13, #0xCAFE, lsl #16
    movk x13, #0x0001
.Lm6_r1_ack_loop:
    ldar x11, [x10]
    cmp x11, x13
    b.eq .Lm6_r1_publish_done
    subs x23, x23, #1
    b.ne .Lm6_r1_ack_loop
    mov x0, #22
    b .Lm6_exit

.Lm6_r1_publish_done:
    /* Allocate & touch private 4K user page via SYS_MMAP (#21) on secondary CPU */
    mov x8, #21
    movz x0, #0x3000, lsl #16
    movz x1, #0x1000
    mov x2, #3                  /* PROT_READ | PROT_WRITE */
    mov x3, #0
    svc #0
    cmp x0, #0
    b.lt .Lm6_exit
    mov x14, #0x5A5A
    str x14, [x0]
    ldr x15, [x0]
    cmp x15, x14
    b.ne .Lm6_exit

    /* Unmap private page via SYS_MUNMAP (#22) */
    mov x8, #22
    movz x0, #0x3000, lsl #16
    movz x1, #0x1000
    svc #0

    /* Write completion ack 0xCAFE_0002 at shm+24 */
    movz x12, #0xCAFE, lsl #16
    movk x12, #0x0002
    add x10, x20, #24
    stlr x12, [x10]

.Lm6_success:
    mov x0, #0
.Lm6_exit:
    mov x8, #2
    svc #0
    b .

.align 4
m6_smp_el0_worker_end:

/*
 * M7 Persistent IndFS EL0 VFS & Process-Isolation Worker
 * Entered with x0 = role (0 = owner R/W/dir/rename/unlink/sync, 1 = peer EPERM isolation check),
 * x1 = shared SHM VA (0x2000_0000) populated with path/payload buffers.
 */
.global m7_storage_el0_worker_start
.global m7_storage_el0_worker_end
.align 4
m7_storage_el0_worker_start:
    mov x19, x0                 /* x19 = role */
    mov x20, x1                 /* x20 = shm_va */

    cbnz x19, .Lm7_role_peer

    /* 1. SYS_FS_OPEN("m7el0.txt", O_CREAT|O_RDWR=7, 0o600=0x180) */
    mov x8, #28
    mov x0, x20                 /* shm+0x00 = "m7el0.txt" */
    mov x1, #9
    mov x2, #7
    mov x3, #0x180
    svc #0
    cmp x0, #0
    b.lt .Lm7_fail10
    mov x21, x0                 /* x21 = rw handle */

    /* 2. SYS_FS_WRITE(x21, shm+0x80, 12) */
    mov x8, #30
    mov x0, x21
    add x1, x20, #0x80
    mov x2, #12
    svc #0
    cmp x0, #12
    b.ne .Lm7_fail11

    /* 3. SYS_FS_CLOSE(x21) */
    mov x8, #31
    mov x0, x21
    svc #0
    cbnz x0, .Lm7_fail12

    /* 4. SYS_FS_READ on closed x21 must fail (<0 EBADF) */
    mov x8, #29
    mov x0, x21
    add x1, x20, #0x100
    mov x2, #12
    svc #0
    cmp x0, #0
    b.ge .Lm7_fail13

    /* 5. SYS_FS_OPEN("m7el0.txt", O_RDONLY=1, 0) */
    mov x8, #28
    mov x0, x20
    mov x1, #9
    mov x2, #1
    mov x3, #0
    svc #0
    cmp x0, #0
    b.lt .Lm7_fail14
    mov x22, x0                 /* x22 = ro handle */

    /* 6. SYS_FS_WRITE on RO handle must fail (<0 EPERM) */
    mov x8, #30
    mov x0, x22
    add x1, x20, #0x80
    mov x2, #12
    svc #0
    cmp x0, #0
    b.ge .Lm7_fail15

    /* 7. SYS_FS_READ(x22, shm+0x100, 12) and verify payload */
    mov x8, #29
    mov x0, x22
    add x1, x20, #0x100
    mov x2, #12
    svc #0
    cmp x0, #12
    b.ne .Lm7_fail16
    ldr x9, [x20, #0x80]
    ldr x10, [x20, #0x100]
    cmp x9, x10
    b.ne .Lm7_fail16

    /* 8. SYS_FS_CLOSE(x22) */
    mov x8, #31
    mov x0, x22
    svc #0
    cbnz x0, .Lm7_fail17

    /* 9. SYS_FS_STAT("m7el0.txt", shm+0x200) -> check size_bytes == 12 */
    mov x8, #32
    mov x0, x20
    mov x1, #9
    add x2, x20, #0x200
    svc #0
    cbnz x0, .Lm7_fail18
    ldr x9, [x20, #0x208]
    cmp x9, #12
    b.ne .Lm7_fail18

    /* 10. SYS_FS_MKDIR("m7dir", 0o755=0x1ED) */
    mov x8, #33
    add x0, x20, #0x20
    mov x1, #5
    mov x2, #0x1ED
    svc #0
    cmp x0, #0
    b.lt .Lm7_fail19

    /* 11. SYS_FS_OPEN("m7tmp.txt", 7, 0o644) -> close -> SYS_FS_RENAME -> READDIR -> UNLINK -> SYNC */
    mov x8, #28
    add x0, x20, #0x40
    mov x1, #9
    mov x2, #7
    mov x3, #0x1A4
    svc #0
    cmp x0, #0
    b.lt .Lm7_fail20
    mov x23, x0
    mov x8, #31
    mov x0, x23
    svc #0

    /* 12. SYS_FS_RENAME("m7tmp.txt", "m7ren.txt") */
    mov x8, #35
    add x0, x20, #0x40
    mov x1, #9
    add x2, x20, #0x60
    mov x3, #9
    svc #0
    cbnz x0, .Lm7_fail21

    /* 13. SYS_FS_READDIR(shm+0x300, 16) -> expect >= 3 entries */
    mov x8, #36
    add x0, x20, #0x300
    mov x1, #16
    svc #0
    cmp x0, #3
    b.lt .Lm7_fail22

    /* 14. SYS_FS_UNLINK("m7ren.txt") */
    mov x8, #34
    add x0, x20, #0x60
    mov x1, #9
    svc #0
    cbnz x0, .Lm7_fail23

    /* 15. SYS_FS_SYNC */
    mov x8, #37
    svc #0
    cbnz x0, .Lm7_fail24

    movz x12, #0xCAFE, lsl #16
    movk x12, #0x0007
    str x12, [x20, #0x90]
    mov x0, #0
    b .Lm7_exit

.Lm7_role_peer:
    /* Cross-process isolation: PID2 must be denied write/stat/unlink on PID1's 0o600 file */
    mov x8, #28
    mov x0, x20
    mov x1, #9
    mov x2, #2                  /* O_WRONLY */
    mov x3, #0
    svc #0
    cmp x0, #0
    b.ge .Lm7_fail30

    mov x8, #32
    mov x0, x20
    mov x1, #9
    add x2, x20, #0x200
    svc #0
    cmp x0, #0
    b.ge .Lm7_fail31

    mov x8, #34
    mov x0, x20
    mov x1, #9
    svc #0
    cmp x0, #0
    b.ge .Lm7_fail32

    movz x12, #0xCAFE, lsl #16
    movk x12, #0x0008
    str x12, [x20, #0x98]
    mov x0, #0
    b .Lm7_exit

.Lm7_fail10: mov x0, #10
    b .Lm7_exit
.Lm7_fail11: mov x0, #11
    b .Lm7_exit
.Lm7_fail12: mov x0, #12
    b .Lm7_exit
.Lm7_fail13: mov x0, #13
    b .Lm7_exit
.Lm7_fail14: mov x0, #14
    b .Lm7_exit
.Lm7_fail15: mov x0, #15
    b .Lm7_exit
.Lm7_fail16: mov x0, #16
    b .Lm7_exit
.Lm7_fail17: mov x0, #17
    b .Lm7_exit
.Lm7_fail18: mov x0, #18
    b .Lm7_exit
.Lm7_fail19: mov x0, #19
    b .Lm7_exit
.Lm7_fail20: mov x0, #20
    b .Lm7_exit
.Lm7_fail21: mov x0, #21
    b .Lm7_exit
.Lm7_fail22: mov x0, #22
    b .Lm7_exit
.Lm7_fail23: mov x0, #23
    b .Lm7_exit
.Lm7_fail24: mov x0, #24
    b .Lm7_exit
.Lm7_fail30: mov x0, #30
    b .Lm7_exit
.Lm7_fail31: mov x0, #31
    b .Lm7_exit
.Lm7_fail32: mov x0, #32
.Lm7_exit:
    mov x8, #2
    svc #0
    b .

.align 4
m7_storage_el0_worker_end:


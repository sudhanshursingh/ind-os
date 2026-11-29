/*
 * Canonical ARM64 EL0 Daemon Runtime Trampoline (shared across init, devmgr, logd, uxd)
 *
 * Captures kernel-provided capability arguments x0..x5 at process entry, provides a
 * stack-allocated El0Resp (96B) + El0Req (288B) C-ABI frame, executes real SVC #0
 * syscalls and mapped shared-memory accesses at EL0, and terminates via SYS_EXIT.
 */

.section .text.start, "ax"
.global indus_el0_start
indus_el0_start:
    /* Preserve initial capability handles passed by kernel in x0..x5 */
    mov x21, x0
    mov x22, x1
    mov x23, x2
    mov x24, x3
    mov x25, x4
    mov x26, x5

    /* Allocate 448 bytes on user stack: [sp+0..+96] = El0Resp, [sp+96..+448] = El0Req */
    sub sp, sp, #448
    mov x19, sp
    add x20, sp, #96

    /* Zero 448-byte frame */
    mov x9, sp
    add x10, sp, #448
.Lzero_frame:
    stp xzr, xzr, [x9], #16
    cmp x9, x10
    b.lt .Lzero_frame

    /* Store captured boot_args[0..6] at resp + 16..56 */
    stp x21, x22, [x19, #16]
    stp x23, x24, [x19, #32]
    stp x25, x26, [x19, #48]

    mov x27, #0 /* phase = 0 */

.Lstep_loop:
    /* Default req.op = 0 (EL0_OP_EXIT) before each step */
    str xzr, [x20, #0]
    mov x0, x27
    mov x1, x19
    mov x2, x20
    bl indus_el0_daemon_step

    /* Check returned decision and req.op */
    cbz x0, .Ldo_exit
    ldr x9, [x20, #0]
    cbz x9, .Ldo_exit
    cmp x9, #1
    b.eq .Ldo_syscall
    cmp x9, #2
    b.eq .Ldo_shm_write

    /* Unknown op -> fail-safe exit(-22) */
    mov x0, #-22
    b .Lissue_exit

.Ldo_syscall:
    ldr x8, [x20, #8]
    ldp x0, x1, [x20, #16]
    ldp x2, x3, [x20, #32]
    ldp x4, x5, [x20, #48]
    svc #0
    stp x0, x1, [x19, #0]
    add x27, x27, #1
    b .Lstep_loop

.Ldo_shm_write:
    /* args[0] = mapped SHM base VA; write 8 x u32 from req.shm_words (+64), dsb, readback -> resp.shm_readback (+64) */
    ldr x9, [x20, #16]
    ldp w10, w11, [x20, #64]
    stp w10, w11, [x9, #0]
    ldp w12, w13, [x20, #72]
    stp w12, w13, [x9, #8]
    ldp w14, w15, [x20, #80]
    stp w14, w15, [x9, #16]
    ldp w16, w17, [x20, #88]
    stp w16, w17, [x9, #24]
    dsb sy
    ldp w10, w11, [x9, #0]
    stp w10, w11, [x19, #64]
    ldp w12, w13, [x9, #8]
    stp w12, w13, [x19, #72]
    ldp w14, w15, [x9, #16]
    stp w14, w15, [x19, #80]
    ldp w16, w17, [x9, #24]
    stp w16, w17, [x19, #88]
    stp xzr, xzr, [x19, #0]
    add x27, x27, #1
    b .Lstep_loop

.Ldo_exit:
    ldr x0, [x20, #16]
.Lissue_exit:
    mov x8, #2 /* SYS_EXIT */
    svc #0
.Lspin:
    wfe
    b .Lspin

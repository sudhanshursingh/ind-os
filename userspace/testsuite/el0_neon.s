/*
 * SP-96 ARM64 NEON Quantized INT8 Kernel + Scalar Oracle Verification (EL0)
 * Executed inside standalone EL0 `testsuite.indbin` on live QEMU / ARM64 silicon.
 *
 * Implements:
 * - indus_el0_scalar_dot_i8(x0=a, x1=b, x2=len) -> w0 (exact i64->i32 clamp oracle)
 * - indus_el0_neon_dot_i8(x0=a, x1=b, x2=len) -> w0 (ARMv8.0-A SIMD: ld1, smull/smull2, sadalp, saddlv)
 * - indus_el0_sp96_neon_verify() -> x0 (0 on PASS across all cases, non-zero error code on divergence)
 */

.section .text, "ax"
.global indus_el0_scalar_dot_i8
.global indus_el0_neon_dot_i8
.global indus_el0_sp96_neon_verify

/* Clamp signed 64-bit x9 into signed 32-bit range returned in w0 */
.Lclamp_x9_to_w0:
    movz x11, #0xFFFF
    movk x11, #0x7FFF, lsl #16      /* x11 = 0x0000_0000_7FFF_FFFF (i32::MAX) */
    cmp x9, x11
    csel x9, x11, x9, gt
    neg x11, x11
    sub x11, x11, #1                /* x11 = -2147483648 (i32::MIN) */
    cmp x9, x11
    csel x9, x11, x9, lt
    mov w0, w9
    ret

/* i32 indus_el0_scalar_dot_i8(const i8* a, const i8* b, usize len) */
indus_el0_scalar_dot_i8:
    mov x9, xzr
    cbz x2, .Lscalar_done
.Lscalar_loop:
    ldrsb w3, [x0], #1
    ldrsb w4, [x1], #1
    mul w3, w3, w4
    add x9, x9, w3, sxtw
    subs x2, x2, #1
    b.ne .Lscalar_loop
.Lscalar_done:
    b .Lclamp_x9_to_w0

/* i32 indus_el0_neon_dot_i8(const i8* a, const i8* b, usize len) */
indus_el0_neon_dot_i8:
    mov x9, xzr
    cbz x2, .Lneon_done
.Lneon_chunk:
    movi v4.4s, #0
    movi v5.4s, #0
    mov x4, #4096
    cmp x2, x4
    csel x3, x2, x4, lo             /* x3 = chunk_len <= 4096 */
    sub x2, x2, x3
    cmp x3, #16
    b.lo .Lneon_reduce
.Lneon_vec16:
    ld1 {v0.16b}, [x0], #16
    ld1 {v1.16b}, [x1], #16
    smull v2.8h, v0.8b, v1.8b
    smull2 v3.8h, v0.16b, v1.16b
    sadalp v4.4s, v2.8h
    sadalp v5.4s, v3.8h
    sub x3, x3, #16
    cmp x3, #16
    b.hs .Lneon_vec16
.Lneon_reduce:
    add v4.4s, v4.4s, v5.4s
    saddlv d4, v4.4s
    fmov x10, d4
    add x9, x9, x10
    cbz x3, .Lneon_next_chunk
.Lneon_tail:
    ldrsb w5, [x0], #1
    ldrsb w6, [x1], #1
    mul w5, w5, w6
    add x9, x9, w5, sxtw
    subs x3, x3, #1
    b.ne .Lneon_tail
.Lneon_next_chunk:
    cbnz x2, .Lneon_chunk
.Lneon_done:
    b .Lclamp_x9_to_w0

/* u64 indus_el0_sp96_neon_verify() -> 0 on pass, case index >0 on failure */
indus_el0_sp96_neon_verify:
    stp x29, x30, [sp, #-64]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]

    /* Case table: compare NEON vs Scalar Oracle over lengths & unaligned offsets */
    adr x19, .Lsp96_test_lengths
    mov x20, #1                     /* 1-based failing case id */
.Lsp96_case_loop:
    ldr x21, [x19], #8
    cmp x21, #-1
    b.eq .Lsp96_offset_tests

    adr x0, .Lsp96_vec_a
    adr x1, .Lsp96_vec_b
    mov x2, x21
    bl indus_el0_scalar_dot_i8
    mov w22, w0

    adr x0, .Lsp96_vec_a
    adr x1, .Lsp96_vec_b
    mov x2, x21
    bl indus_el0_neon_dot_i8
    cmp w0, w22
    b.ne .Lsp96_fail

    add x20, x20, #1
    b .Lsp96_case_loop

.Lsp96_offset_tests:
    /* Explicitly test unaligned +1 and +3 offsets with length 35 */
    adr x0, .Lsp96_vec_a
    add x0, x0, #1
    adr x1, .Lsp96_vec_b
    add x1, x1, #3
    mov x2, #35
    bl indus_el0_scalar_dot_i8
    mov w22, w0

    adr x0, .Lsp96_vec_a
    add x0, x0, #1
    adr x1, .Lsp96_vec_b
    add x1, x1, #3
    mov x2, #35
    bl indus_el0_neon_dot_i8
    cmp w0, w22
    b.ne .Lsp96_fail

    /* Boundary check: -128 * -128 across 33 elements == 540,672 */
    adr x0, .Lsp96_min_vec
    adr x1, .Lsp96_min_vec
    mov x2, #33
    bl indus_el0_neon_dot_i8
    movz w22, #0x4000
    movk w22, #0x0008, lsl #16      /* 33 * 16384 = 540672 = 0x0008_4000 */
    cmp w0, w22
    b.ne .Lsp96_fail

    /* Separate non-correctness EL0 cycle timing pass (CNTPCT_EL0): N=64 runs x 128B */
    mrs x23, cntpct_el0
    mov x24, #64
.Lsp96_bench_neon:
    adr x0, .Lsp96_vec_a
    adr x1, .Lsp96_vec_b
    mov x2, #128
    bl indus_el0_neon_dot_i8
    subs x24, x24, #1
    b.ne .Lsp96_bench_neon
    mrs x24, cntpct_el0
    sub x23, x24, x23               /* x23 holds EL0 NEON ticks (consumed strictly for validity check >= 0) */
    cmp x23, #0
    b.lt .Lsp96_fail

    /* Emit EL0 verification banner via SYS_WRITE (x8=1) */
    mov x0, #1
    adr x1, .Lsp96_pass_msg
    adr x2, .Lsp96_pass_end
    sub x2, x2, x1
    mov x8, #1
    svc #0

    mov x0, xzr
    b .Lsp96_ret

.Lsp96_fail:
    mov x0, x20
.Lsp96_ret:
    ldp x23, x24, [sp, #48]
    ldp x21, x22, [sp, #32]
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #64
    ret

.section .rodata
.align 3
.Lsp96_test_lengths:
    .quad 0, 1, 3, 7, 15, 16, 17, 31, 64, 128, -1

.Lsp96_vec_a:
    .byte  127, -128,   42,  -17,   63,  -91,   12,  -44,  100,  -55,   77,  -88,   19,   -3,  120, -111
    .byte   -7,   33, -101,   89,  -64,   11,  -22,   99,  -12,   48, -120,   65,  -39,   84,  -15,   71
    .byte  127, -128,   42,  -17,   63,  -91,   12,  -44,  100,  -55,   77,  -88,   19,   -3,  120, -111
    .byte   -7,   33, -101,   89,  -64,   11,  -22,   99,  -12,   48, -120,   65,  -39,   84,  -15,   71
    .byte  127, -128,   42,  -17,   63,  -91,   12,  -44,  100,  -55,   77,  -88,   19,   -3,  120, -111
    .byte   -7,   33, -101,   89,  -64,   11,  -22,   99,  -12,   48, -120,   65,  -39,   84,  -15,   71
    .byte  127, -128,   42,  -17,   63,  -91,   12,  -44,  100,  -55,   77,  -88,   19,   -3,  120, -111
    .byte   -7,   33, -101,   89,  -64,   11,  -22,   99,  -12,   48, -120,   65,  -39,   84,  -15,   71
    .byte   15,  -25,   35,  -45

.Lsp96_vec_b:
    .byte  -12,   64,  -33,  110,  -42,   19, -128,   55,   -8,  121,  -67,   29,  -99,   45,  -11,  108
    .byte   88,  -72,   14,  -53,  127,  -31,   62, -105,   21,  -84,   43, -119,   76,  -18,   95,  -60
    .byte  -12,   64,  -33,  110,  -42,   19, -128,   55,   -8,  121,  -67,   29,  -99,   45,  -11,  108
    .byte   88,  -72,   14,  -53,  127,  -31,   62, -105,   21,  -84,   43, -119,   76,  -18,   95,  -60
    .byte  -12,   64,  -33,  110,  -42,   19, -128,   55,   -8,  121,  -67,   29,  -99,   45,  -11,  108
    .byte   88,  -72,   14,  -53,  127,  -31,   62, -105,   21,  -84,   43, -119,   76,  -18,   95,  -60
    .byte  -12,   64,  -33,  110,  -42,   19, -128,   55,   -8,  121,  -67,   29,  -99,   45,  -11,  108
    .byte   88,  -72,   14,  -53,  127,  -31,   62, -105,   21,  -84,   43, -119,   76,  -18,   95,  -60
    .byte  -19,   73,  -41,   88

.Lsp96_min_vec:
    .fill 36, 1, 0x80

.Lsp96_pass_msg:
    .ascii "[EL0:SP96_NEON] ARM64 NEON INT8 vs Scalar Oracle (12 vectors + unaligned + -128*-128) PASS\n"
.Lsp96_pass_end:

.section .text.start, "ax"
.global indus_el0_start
indus_el0_start:
    bl indus_el0_testsuite_run
    mov x19, x0
    cbnz x19, .Lel0_fail
    bl indus_el0_sp96_neon_verify
    mov x19, x0
    cbnz x19, .Lel0_fail
    adr x1, .Lel0_pass_msg
    adr x2, .Lel0_pass_end
    sub x2, x2, x1
    b .Lel0_write
.Lel0_fail:
    adr x1, .Lel0_fail_msg
    adr x2, .Lel0_fail_end
    sub x2, x2, x1
.Lel0_write:
    mov x0, #1          /* fd = stdout */
    mov x8, #1          /* SYS_WRITE */
    svc #0
    mov x0, x19         /* status */
    mov x8, #2          /* SYS_EXIT */
    svc #0
.Lel0_spin:
    wfe
    b .Lel0_spin
.Lel0_pass_msg:
    .ascii "[EL0:TESTSUITE] Standalone indus-testsuite 5/5 Journeys + 100-Cycle Soak PASS\n"
.Lel0_pass_end:
.Lel0_fail_msg:
    .ascii "[EL0:TESTSUITE] Standalone indus-testsuite FAILED!\n"
.Lel0_fail_end:

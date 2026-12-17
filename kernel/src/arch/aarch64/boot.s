/*
 * IndK Boot Entry & Reset Routine (ARM64)
 * Ratified in docs/architecture/boot-spec.md (INDOS-SPEC-BOOT-01)
 *
 * Invariants Enforced:
 * - INV-BOOT-001: Kernel executes in EL1 within <= 50 instructions of entry
 * - INV-BOOT-002: Stack pointer is strictly 16-byte aligned
 * - INV-BOOT-003: x0 preserves DTB pointer and validates magic 0xd00dfeed
 */

.section .text.boot, "ax"
.global _start
.type _start, @function

_start:
    /* ARM64 Linux Kernel Image Header (64 bytes) for ABOOT/LK and AVB 2.0 */
    b .Lreal_start
    nop
    .quad 0x80000          /* 0x08: text_offset (512KB offset in DRAM) */
    .quad 0x200000         /* 0x10: image_size */
    .quad 0x0c             /* 0x18: flags: 16KB page, little endian, any placement */
    .quad 0                /* 0x20: reserved */
    .quad 0                /* 0x28: reserved */
    .quad 0                /* 0x30: reserved */
    .ascii "ARM\x64"       /* 0x38: magic 'ARM\x64' */
    .word 0                /* 0x3c: flags/res5 */

.Lreal_start:
    /* Preserve DTB pointer passed in x0 by bootloader / QEMU */
    mov x19, x0
    /* Capture actual bootloader entry CurrentEL (x20) and cold-boot CNTPCT_EL0 (x23) */
    mrs x20, CurrentEL
    mrs x23, cntpct_el0
    mov x21, xzr
    mov x22, xzr
    mov x24, xzr

    /* Check current Exception Level (CurrentEL[3:2]) */
    lsr x1, x20, #2
    cmp x1, #1
    b.eq .Lin_el1
    cmp x1, #2
    b.eq .Ldrop_from_el2

    /* Unexpected EL3 or EL0 -> halt immediately */
    b .Lemergency_halt

.Ldrop_from_el2:
    /* Capture pre-write ICC_SRE_EL2, enable EL1 sysreg access (SRE | Enable), read back, and clear ICH_HCR_EL2 */
    mrs x2, id_aa64pfr0_el1
    ubfx x2, x2, #24, #4
    cbz x2, .Lskip_el2_sre_read
    mrs x21, s3_4_c12_c9_5
    mov x22, #1
    mov x3, #0x9
    orr x3, x21, x3         /* Bit 3: Enable (no EL2 trap on ICC_*_EL1), Bit 0: SRE */
    msr s3_4_c12_c9_5, x3
    isb
    mrs x24, s3_4_c12_c9_5  /* Read back actual hardware/EL3-permitted ICC_SRE_EL2 bits */
    msr s3_4_c12_c11_0, xzr /* Clear ICH_HCR_EL2 so no virtual GIC state leaks to EL1 */
    isb
.Lskip_el2_sre_read:

    /* Configure HCR_EL2: Bit 31 (RW) = 1 (AArch64 execution state for EL1) */
    mov x2, #(1 << 31)
    msr hcr_el2, x2

    /* Disable EL2 FP/SIMD traps */
    msr cptr_el2, xzr

    /* Enable Non-secure EL1 timer access */
    mrs x2, cnthctl_el2
    orr x2, x2, #3          /* EL1PCEN (bit 1) and EL1PCTEN (bit 0) */
    msr cnthctl_el2, x2
    msr cntvoff_el2, xzr

    /* Configure SPSR_EL2: Return to EL1h (mode 0b0101) with all interrupts masked (DAIF = 0b1111) */
    mov x2, #0x3c5
    msr spsr_el2, x2

    /* Set return target to .Lin_el1 */
    adr x2, .Lin_el1
    msr elr_el2, x2

    /* Execute Exception Return to EL1 (INV-BOOT-001 satisfied in <= 20 instructions) */
    eret

.Lin_el1:
    /* Invalidate and enable L1 Instruction Cache early so BSS zeroing & early page-table walks execute cached */
    ic iallu
    dsb sy
    isb
    mrs x1, sctlr_el1
    orr x1, x1, #(1 << 12) /* SCTLR_EL1.I */
    msr sctlr_el1, x1
    isb

    /* Enable Advanced SIMD and Floating-Point in EL1/EL0 (CPACR_EL1.FPEN = 0b11) */
    mov x1, #(3 << 20)
    msr cpacr_el1, x1
    /* Enable non-destructive EL0 reads of CNTPCT_EL0 and CNTFRQ_EL0 (CNTKCTL_EL1.EL0PCTEN = 1) */
    mrs x1, cntkctl_el1
    orr x1, x1, #1
    msr cntkctl_el1, x1
    isb

    /* Initialize stack pointer to top of early stack */
    ldr x1, =__stack_top
    mov sp, x1

    /* INV-BOOT-002: Verify 16-byte stack alignment */
    mov x1, sp
    tst x1, #0xf
    b.ne .Lstack_misaligned_panic

    /* Install Exception Vector Table (VBAR_EL1) */
    ldr x1, =__vector_table
    msr vbar_el1, x1
    isb

    /* Clear BSS segment (__bss_start to __bss_end) with 16-byte stores */
    ldr x1, =__bss_start
    ldr x2, =__bss_end
    sub x3, x2, #16
.Lclear_bss_loop16:
    cmp x1, x3
    b.gt .Lclear_bss_loop
    stp xzr, xzr, [x1], #16
    b .Lclear_bss_loop16
.Lclear_bss_loop:
    cmp x1, x2
    b.ge .Lclear_bss_done
    str xzr, [x1], #8
    b .Lclear_bss_loop

.Lclear_bss_done:
    /* Record entry CurrentEL, CNTPCT_EL0, and pre/post ICC_SRE_EL2 after BSS clear */
    ldr x1, =INDK_ENTRY_CURRENT_EL
    str x20, [x1]
    ldr x1, =INDK_ENTRY_CNTPCT_EL0
    str x23, [x1]
    ldr x1, =INDK_ENTRY_ICC_SRE_EL2
    str x21, [x1]
    ldr x1, =INDK_ENTRY_ICC_SRE_EL2_POST
    str x24, [x1]
    ldr x1, =INDK_ENTRY_ICC_SRE_EL2_VALID
    str x22, [x1]

    /* Restore DTB pointer from x19 and validate safely before passing to Rust kernel_main */
    mov x0, x19
    cbz x0, .Ldtb_corrupted_panic

    /* Reject invalid low (< 4 KiB), non-48-bit-canonical/high, or unaligned pointers before [x0] load */
    mov x1, #0x1000
    cmp x0, x1
    b.lo .Ldtb_corrupted_panic
    lsr x1, x0, #48
    cbnz x1, .Ldtb_corrupted_panic
    tst x0, #0x3
    b.ne .Ldtb_corrupted_panic

    /* 1. Magic check: 0xd00dfeed (big-endian at offset +0) */
    ldr w1, [x0, #0]
    rev w1, w1
    ldr w2, =0xd00dfeed
    cmp w1, w2
    b.ne .Ldtb_corrupted_panic

    /* 2. totalsize check (+4): must be in [40, 16 MiB] */
    ldr w1, [x0, #4]
    rev w1, w1
    cmp w1, #40
    b.lo .Ldtb_corrupted_panic
    movz w2, #0x100, lsl #16
    cmp w1, w2
    b.hi .Ldtb_corrupted_panic

    /* 3. off_dt_struct (+8) & off_dt_strings (+12) bounds within [40, totalsize) */
    ldr w2, [x0, #8]
    rev w2, w2
    cmp w2, #40
    b.lo .Ldtb_corrupted_panic
    cmp w2, w1
    b.hs .Ldtb_corrupted_panic

    ldr w3, [x0, #12]
    rev w3, w3
    cmp w3, #40
    b.lo .Ldtb_corrupted_panic
    cmp w3, w1
    b.hs .Ldtb_corrupted_panic

    /* 4. size_dt_strings (+32) and size_dt_struct (+36) must fit within totalsize without wrap */
    ldr w4, [x0, #32]
    rev w4, w4
    add x5, x3, x4
    cmp x5, x1
    b.hi .Ldtb_corrupted_panic

    ldr w4, [x0, #36]
    rev w4, w4
    add x5, x2, x4
    cmp x5, x1
    b.hi .Ldtb_corrupted_panic

.Lpass_valid_dtb:
    /* Call freestanding Rust kernel entry point: kernel_main(dtb_addr: usize) */
    bl kernel_main

    /* If kernel_main returns, park CPU safely with interrupts masked */
.Lemergency_halt:
    msr daifset, #0xf
    wfe
    b .Lemergency_halt

.Lstack_misaligned_panic:
    msr daifset, #0xf
    wfe
    b .Lstack_misaligned_panic

.Ldtb_corrupted_panic:
    /* Invalid/null/corrupted DTB: never enter kernel_main or fabricate memory defaults */
    mov x0, xzr
    msr daifset, #0xf
    wfe
    b .Ldtb_corrupted_panic

/* ----------------------------------------------------------------
 * PSCI Secondary CPU Physical Entry Point (_secondary_start)
 * Entered from PSCI CPU_ON at EL2 or EL1 with MMU off, DAIF masked,
 * and x0 = logical cpu_id (context_id).
 * ---------------------------------------------------------------- */
.global _secondary_start
_secondary_start:
    msr daifset, #0xf
    mov x19, x0                 /* Preserve logical cpu_id */

    mrs x1, CurrentEL
    lsr x1, x1, #2
    cmp x1, #2
    b.ne .Lsec_el1

    /* Drop EL2 -> EL1h cleanly, unlocking GICv3 SRE & timer access */
    mov x2, #(1 << 31)          /* HCR_EL2.RW = 1 (AArch64 EL1) */
    msr hcr_el2, x2
    mrs x2, cnthctl_el2
    orr x2, x2, #3              /* EL1PCTEN | EL1PCEN */
    msr cnthctl_el2, x2
    msr cntvoff_el2, xzr
    msr cptr_el2, xzr

    mrs x2, id_aa64pfr0_el1
    ubfx x2, x2, #24, #4
    cbz x2, .Lsec_skip_icc_sre_el2
    mrs x2, s3_4_c12_c9_5       /* ICC_SRE_EL2 */
    orr x2, x2, #0xf            /* SRE | DFB | DIB | Enable */
    msr s3_4_c12_c9_5, x2
    isb
    msr s3_4_c12_c11_0, xzr     /* ICH_HCR_EL2 = 0 */
.Lsec_skip_icc_sre_el2:

    ldr x2, =0x30d00800
    msr sctlr_el1, x2
    mov x2, #0x3c5              /* EL1h, D|A|I|F masked */
    msr spsr_el2, x2
    adr x2, .Lsec_el1
    msr elr_el2, x2
    isb
    eret

.Lsec_el1:
    msr spsel, #1
    isb
    mov x1, #(3 << 20)          /* CPACR_EL1.FPEN = 0b11 */
    msr cpacr_el1, x1
    mrs x1, cntkctl_el1
    orr x1, x1, #3
    msr cntkctl_el1, x1
    isb

    cmp x19, #8
    b.hs .Lsec_halt

    /* Index 64-byte SecondaryBootBlock at SECONDARY_BOOT_PARAMS[cpu_id] */
    ldr x1, =SECONDARY_BOOT_PARAMS
    lsl x2, x19, #6
    add x1, x1, x2

    ldr x20, [x1, #0]           /* stack_top_phys */
    cbz x20, .Lsec_halt
    mov sp, x20
    ldr x21, [x1, #8]           /* stack_top_virt */
    ldr x2,  [x1, #16]          /* kernel_root_phys (TTBR1_EL1) */
    ldr x3,  [x1, #24]          /* boot_ttbr0_phys (TTBR0_EL1) */
    ldr x4,  [x1, #32]          /* mair_el1 */
    ldr x5,  [x1, #40]          /* tcr_el1 */
    ldr x22, [x1, #48]          /* entry_virt */
    ldr x23, [x1, #56]          /* percpu_virt (TPIDR_EL1) */

    cbz x2, .Lsec_halt
    cbz x22, .Lsec_halt

    msr mair_el1, x4
    msr tcr_el1, x5
    msr ttbr0_el1, x3
    msr ttbr1_el1, x2
    dsb ishst
    isb
    tlbi vmalle1
    dsb ish
    isb

    ldr x6, =__vector_table
    msr vbar_el1, x6
    msr tpidr_el1, x23
    isb

    mrs x6, sctlr_el1
    orr x6, x6, #(1 << 0)       /* M: MMU enable */
    orr x6, x6, #(1 << 2)       /* C: Data cache */
    orr x6, x6, #(1 << 12)      /* I: Instruction cache */
    msr sctlr_el1, x6
    isb

    mov sp, x21
    mov x0, x19
    br x22

.Lsec_halt:
    msr daifset, #0xf
    wfe
    b .Lsec_halt

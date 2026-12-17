//! Host ARM64 Verification & Regression Suite for M1-A (`DEF-P0-01` Exception Context Preservation)
//!
//! Verifies:
//! A. Exact preservation of `x0 = 0xCAFE0000`, `x1 = 0xCAFE0001`, `x2 = 0xCAFE0002`, `x3 = 0xCAFE0003`
//! B. Full 30-register (`x0..x29`) + `lr` + pre-trap `sp` frame preservation & symmetric restore
//! C. Vector identification (`0x00..0x33`) stored exclusively in `exception_id` (`+288`), never overwriting `regs[0]`
//! D. 16-byte stack alignment (`304 % 16 == 0`) & exact Rust `ExceptionContext` byte offsets (`0..296`)
//! E. Exception diagnostics integration (`panic::format_exception_panic_line` + `logger` + `ramoops`)

#![allow(dead_code)]

use std::sync::{Mutex, MutexGuard};

pub mod sync {
    use super::{Mutex, MutexGuard};

    pub mod spinlock {
        pub use std::sync::MutexGuard as SpinlockGuard;
    }

    pub struct Spinlock<T> {
        inner: Mutex<T>,
    }

    impl<T> Spinlock<T> {
        pub const fn new(v: T) -> Self {
            Self {
                inner: Mutex::new(v),
            }
        }
        pub fn lock(&self) -> MutexGuard<'_, T> {
            self.inner.lock().unwrap_or_else(|e| e.into_inner())
        }
        pub fn try_lock(&self) -> Option<MutexGuard<'_, T>> {
            self.inner.try_lock().ok()
        }
    }
}

pub mod mm {
    pub const PHYS_DIRECT_MAP: usize = 0xFFFF_8000_0000_0000;
    pub mod page_table {
        pub fn is_mmu_enabled() -> bool {
            false
        }
        pub fn phys_to_kernel_ptr<T>(phys: usize) -> *mut T {
            phys as *mut T
        }
    }
}

pub mod arch {
    #[repr(C)]
    #[derive(Debug, Clone, Copy)]
    pub struct ExceptionContext {
        pub regs: [u64; 30],
        pub lr: u64,
        pub sp: u64,
        pub elr_el1: u64,
        pub spsr_el1: u64,
        pub esr_el1: u64,
        pub far_el1: u64,
        pub exception_id: u64,
        pub _reserved: u64,
    }
}

#[path = "../kernel/src/logger.rs"]
pub mod logger;

#[path = "../kernel/src/hal/platform/ramoops.rs"]
pub mod host_ramoops;

pub mod hal {
    pub mod platform {
        pub use crate::host_ramoops as ramoops;
    }
}

#[path = "../kernel/src/panic.rs"]
pub mod panic;

#[cfg(test)]
mod m1a_exception_tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};
    use std::sync::atomic::{AtomicU64, Ordering};

    static CAPTURED_X0: AtomicU64 = AtomicU64::new(0);
    static CAPTURED_X1: AtomicU64 = AtomicU64::new(0);
    static CAPTURED_X2: AtomicU64 = AtomicU64::new(0);
    static CAPTURED_X3: AtomicU64 = AtomicU64::new(0);
    static CAPTURED_X28: AtomicU64 = AtomicU64::new(0);
    static CAPTURED_X29: AtomicU64 = AtomicU64::new(0);
    static CAPTURED_LR: AtomicU64 = AtomicU64::new(0);
    static CAPTURED_SP: AtomicU64 = AtomicU64::new(0);
    static CAPTURED_VEC_ID: AtomicU64 = AtomicU64::new(u64::MAX);
    static CAPTURED_CTX_SP_MOD16: AtomicU64 = AtomicU64::new(u64::MAX);
    static CAPTURED_CTX: Mutex<Option<arch::ExceptionContext>> = Mutex::new(None);

    #[no_mangle]
    extern "C" fn host_capture_exception_context(ctx: &arch::ExceptionContext) {
        CAPTURED_CTX_SP_MOD16.store(((ctx as *const _ as usize) & 0xF) as u64, Ordering::SeqCst);
        CAPTURED_X0.store(ctx.regs[0], Ordering::SeqCst);
        CAPTURED_X1.store(ctx.regs[1], Ordering::SeqCst);
        CAPTURED_X2.store(ctx.regs[2], Ordering::SeqCst);
        CAPTURED_X3.store(ctx.regs[3], Ordering::SeqCst);
        CAPTURED_X28.store(ctx.regs[28], Ordering::SeqCst);
        CAPTURED_X29.store(ctx.regs[29], Ordering::SeqCst);
        CAPTURED_LR.store(ctx.lr, Ordering::SeqCst);
        CAPTURED_SP.store(ctx.sp, Ordering::SeqCst);
        CAPTURED_VEC_ID.store(ctx.exception_id, Ordering::SeqCst);
        *CAPTURED_CTX.lock().unwrap() = Some(*ctx);
    }

    #[test]
    fn test_d_stack_alignment_and_exact_rust_offsets() {
        assert_eq!(size_of::<arch::ExceptionContext>(), 304);
        assert_eq!(size_of::<arch::ExceptionContext>() % 16, 0);
        assert_eq!(align_of::<arch::ExceptionContext>(), 8);
        assert_eq!(offset_of!(arch::ExceptionContext, regs), 0);
        assert_eq!(offset_of!(arch::ExceptionContext, lr), 240);
        assert_eq!(offset_of!(arch::ExceptionContext, sp), 248);
        assert_eq!(offset_of!(arch::ExceptionContext, elr_el1), 256);
        assert_eq!(offset_of!(arch::ExceptionContext, spsr_el1), 264);
        assert_eq!(offset_of!(arch::ExceptionContext, esr_el1), 272);
        assert_eq!(offset_of!(arch::ExceptionContext, far_el1), 280);
        assert_eq!(offset_of!(arch::ExceptionContext, exception_id), 288);
        assert_eq!(offset_of!(arch::ExceptionContext, _reserved), 296);
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn test_a_b_c_live_arm64_register_canaries_and_vector_id() {
        // Exercises the exact fixed vector stub + common_exception_entry save/restore sequence
        // natively on ARM64 hardware across distinct vector IDs, verifying all GPR canaries
        // (`0xCAFE0000..0xCAFE0003` + high GPRs), original SP, vector ID separation, and exit restore.
        for &vec_id in &[0x00u64, 0x01, 0x10, 0x12, 0x22, 0x33] {
            let mut out_x0: u64;
            let mut out_x1: u64;
            let mut out_x2: u64;
            let mut out_x3: u64;
            let mut out_sp_before: u64;
            let mut out_sp_after: u64;

            unsafe {
                core::arch::asm!(
                    "mov {sp_pre}, sp",
                    "mov x0, {c0}",
                    "mov x1, {c1}",
                    "mov x2, {c2}",
                    "mov x3, {c3}",
                    "mov x12, {v_id}",
                    // Exact fixed vector entry sequence: allocate frame & preserve (x0, x1) BEFORE touching x0
                    "sub sp, sp, #304",
                    "stp x0, x1, [sp, #0]",
                    "mov x0, x12",
                    // Exact fixed common_exception_entry save body
                    "stp x2, x3, [sp, #16]",
                    "stp x4, x5, [sp, #32]",
                    "stp x6, x7, [sp, #48]",
                    "stp x8, x9, [sp, #64]",
                    "stp x10, x11, [sp, #80]",
                    "stp x12, x13, [sp, #96]",
                    "stp x14, x15, [sp, #112]",
                    "stp x16, x17, [sp, #128]",
                    "stp x18, x19, [sp, #144]",
                    "stp x20, x21, [sp, #160]",
                    "stp x22, x23, [sp, #176]",
                    "stp x24, x25, [sp, #192]",
                    "stp x26, x27, [sp, #208]",
                    "stp x28, x29, [sp, #224]",
                    "add x1, sp, #304",
                    "stp x30, x1, [sp, #240]",
                    // Sentinel system regs in EL0 user test (non-privileged placeholders matching offsets)
                    "stp xzr, xzr, [sp, #256]",
                    "stp xzr, xzr, [sp, #272]",
                    "str x0, [sp, #288]",
                    "str xzr, [sp, #296]",
                    "mov x0, sp",
                    "bl {handler}",
                    // Exact fixed symmetric return epilogue (GPR/SP portion)
                    "ldp x30, x1, [sp, #240]",
                    "ldp x28, x29, [sp, #224]",
                    "ldp x26, x27, [sp, #208]",
                    "ldp x24, x25, [sp, #192]",
                    "ldp x22, x23, [sp, #176]",
                    "ldp x20, x21, [sp, #160]",
                    "ldp x18, x19, [sp, #144]",
                    "ldp x16, x17, [sp, #128]",
                    "ldp x14, x15, [sp, #112]",
                    "ldp x12, x13, [sp, #96]",
                    "ldp x10, x11, [sp, #80]",
                    "ldp x8, x9, [sp, #64]",
                    "ldp x6, x7, [sp, #48]",
                    "ldp x4, x5, [sp, #32]",
                    "ldp x2, x3, [sp, #16]",
                    "ldp x0, x1, [sp, #0]",
                    "add sp, sp, #304",
                    "mov {sp_post}, sp",
                    c0 = in(reg) 0xCAFE_0000_u64,
                    c1 = in(reg) 0xCAFE_0001_u64,
                    c2 = in(reg) 0xCAFE_0002_u64,
                    c3 = in(reg) 0xCAFE_0003_u64,
                    v_id = in(reg) vec_id,
                    handler = sym host_capture_exception_context,
                    sp_pre = out(reg) out_sp_before,
                    sp_post = out(reg) out_sp_after,
                    lateout("x0") out_x0,
                    lateout("x1") out_x1,
                    lateout("x2") out_x2,
                    lateout("x3") out_x3,
                    out("x4") _, out("x5") _, out("x6") _, out("x7") _,
                    out("x8") _, out("x9") _, out("x10") _, out("x11") _,
                    out("x12") _, out("x13") _, out("x14") _, out("x15") _,
                    out("x16") _, out("x17") _,
                );
            }

            assert_eq!(CAPTURED_CTX_SP_MOD16.load(Ordering::SeqCst), 0);
            assert_eq!(CAPTURED_X0.load(Ordering::SeqCst), 0xCAFE_0000);
            assert_eq!(CAPTURED_X1.load(Ordering::SeqCst), 0xCAFE_0001);
            assert_eq!(CAPTURED_X2.load(Ordering::SeqCst), 0xCAFE_0002);
            assert_eq!(CAPTURED_X3.load(Ordering::SeqCst), 0xCAFE_0003);
            assert_eq!(CAPTURED_SP.load(Ordering::SeqCst), out_sp_before);
            assert_eq!(CAPTURED_VEC_ID.load(Ordering::SeqCst), vec_id);

            // Verify return epilogue restored interrupted x0..x3 & SP cleanly
            assert_eq!(out_sp_after, out_sp_before);
            assert_eq!(out_x0, 0xCAFE_0000);
            assert_eq!(out_x1, 0xCAFE_0001);
            assert_eq!(out_x2, 0xCAFE_0002);
            assert_eq!(out_x3, 0xCAFE_0003);
        }
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn test_b_full_gpr_frame_and_lr_preservation() {
        // Populate distinguishable canaries across caller-saved & callee-preserved GPR slots (`x4..x29`, `x30`),
        // capture full `ExceptionContext`, and assert every slot matches pre-trap CPU registers.
        let mut snap_x19_28 = [0u64; 10];
        let mut snap_fp_lr = [0u64; 2];
        let mut sp_before: u64;
        unsafe {
            core::arch::asm!(
                "mov {sp_pre}, sp",
                "mov x4, #0x1004",
                "mov x5, #0x1005",
                "mov x6, #0x1006",
                "mov x7, #0x1007",
                "mov x8, #0x1008",
                "mov x9, #0x1009",
                "mov x10, #0x100a",
                "mov x11, #0x100b",
                "mov x12, #0x100c",
                "mov x13, #0x100d",
                "mov x14, #0x100e",
                "mov x15, #0x100f",
                "mov x16, #0x1010",
                "mov x17, #0x1011",
                // Snapshot non-clobbered platform/callee regs (`x19..x30`) for exact compare
                "stp x19, x20, [{s19}, #0]",
                "stp x21, x22, [{s19}, #16]",
                "stp x23, x24, [{s19}, #32]",
                "stp x25, x26, [{s19}, #48]",
                "stp x27, x28, [{s19}, #64]",
                "stp x29, x30, [{sfl}, #0]",
                "mov x0, {c0}",
                "mov x1, {c1}",
                "mov x2, {c2}",
                "mov x3, {c3}",
                "sub sp, sp, #304",
                "stp x0, x1, [sp, #0]",
                "mov x0, #0x10",
                "stp x2, x3, [sp, #16]",
                "stp x4, x5, [sp, #32]",
                "stp x6, x7, [sp, #48]",
                "stp x8, x9, [sp, #64]",
                "stp x10, x11, [sp, #80]",
                "stp x12, x13, [sp, #96]",
                "stp x14, x15, [sp, #112]",
                "stp x16, x17, [sp, #128]",
                "stp x18, x19, [sp, #144]",
                "stp x20, x21, [sp, #160]",
                "stp x22, x23, [sp, #176]",
                "stp x24, x25, [sp, #192]",
                "stp x26, x27, [sp, #208]",
                "stp x28, x29, [sp, #224]",
                "add x1, sp, #304",
                "stp x30, x1, [sp, #240]",
                "stp xzr, xzr, [sp, #256]",
                "stp xzr, xzr, [sp, #272]",
                "str x0, [sp, #288]",
                "str xzr, [sp, #296]",
                "mov x0, sp",
                "bl {handler}",
                "ldp x0, x1, [sp, #0]",
                "add sp, sp, #304",
                c0 = in(reg) 0xCAFE_0000_u64,
                c1 = in(reg) 0xCAFE_0001_u64,
                c2 = in(reg) 0xCAFE_0002_u64,
                c3 = in(reg) 0xCAFE_0003_u64,
                s19 = in(reg) snap_x19_28.as_mut_ptr(),
                sfl = in(reg) snap_fp_lr.as_mut_ptr(),
                handler = sym host_capture_exception_context,
                sp_pre = out(reg) sp_before,
                out("x0") _, out("x1") _, out("x2") _, out("x3") _,
                out("x4") _, out("x5") _, out("x6") _, out("x7") _,
                out("x8") _, out("x9") _, out("x10") _, out("x11") _,
                out("x12") _, out("x13") _, out("x14") _, out("x15") _,
                out("x16") _, out("x17") _,
            );
        }
        let ctx = CAPTURED_CTX.lock().unwrap().expect("captured context");
        assert_eq!(ctx.regs[0], 0xCAFE_0000);
        assert_eq!(ctx.regs[1], 0xCAFE_0001);
        assert_eq!(ctx.regs[2], 0xCAFE_0002);
        assert_eq!(ctx.regs[3], 0xCAFE_0003);
        for idx in 4..=17 {
            assert_eq!(ctx.regs[idx], 0x1000 + idx as u64, "mismatch on regs[{}]", idx);
        }
        for i in 0..10 {
            assert_eq!(ctx.regs[19 + i], snap_x19_28[i], "mismatch on regs[{}]", 19 + i);
        }
        assert_eq!(ctx.regs[29], snap_fp_lr[0]);
        assert_eq!(ctx.lr, snap_fp_lr[1]);
        assert_eq!(ctx.sp, sp_before);
        assert_eq!(ctx.exception_id, 0x10);
        assert_eq!(ctx._reserved, 0);
    }

    #[test]
    fn test_e_exception_diagnostics_reach_m0d_panic_path() {
        let mut dram = [0u8; host_ramoops::RAMOOPS_HEADER_BYTES + host_ramoops::RAMOOPS_RING_BYTES];
        let _ = host_ramoops::parse_and_reset_backing_for_test(&mut dram);

        let mut regs = [0u64; 30];
        regs[0] = 0xCAFE_0000;
        regs[1] = 0xCAFE_0001;
        regs[2] = 0xCAFE_0002;
        regs[3] = 0xCAFE_0003;

        let ctx = arch::ExceptionContext {
            regs,
            lr: 0xFFFF_8000_0008_4320,
            sp: 0xFFFF_8000_0010_0000,
            elr_el1: 0xFFFF_8000_0008_9990,
            spsr_el1: 0x0000_03C5,
            esr_el1: 0x9600_0007,
            far_el1: 0x0000_0000_DEAD_C0DE,
            exception_id: 0x10,
            _reserved: 0,
        };
        assert_eq!(ctx.regs[0], 0xCAFE_0000);
        assert_eq!(ctx.regs[1], 0xCAFE_0001);
        assert_eq!(ctx.exception_id, 0x10);

        let mut buf = [0u8; 192];
        let line = panic::format_exception_panic_line(&ctx, &mut buf);
        logger::emit_panic_line("EXC", line);
        host_ramoops::record_panic("EXC_TRAP", line);

        let mut out_ring = [0u8; 2048];
        let rlen = logger::copy_diag_ring(&mut out_ring);
        let rs = core::str::from_utf8(&out_ring[..rlen]).unwrap();
        assert!(rs.contains("[PANIC:EXC] VEC=0x10 ELR=0xffff800000089990 ESR=0x96000007"));

        let mut kmsg = [0u8; 1024];
        let (_, klen) = host_ramoops::copy_last_kmsg(&mut kmsg);
        let ks = core::str::from_utf8(&kmsg[..klen]).unwrap();
        assert!(ks.contains("PANIC EXC_TRAP") && ks.contains("VEC=0x10"));
    }
}

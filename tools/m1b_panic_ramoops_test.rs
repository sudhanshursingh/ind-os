//! M1-B Verification Suite: Early Boot DTB Safety (`boot.s` rules),
//! Panic Interrupt Masking / Recursion Protection (`panic.rs`), & Ramoops Persistence (`ramoops.rs`).

#![allow(dead_code)]

use std::sync::{Mutex, MutexGuard};

pub mod sync {
    use super::{Mutex, MutexGuard};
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
mod m1b_tests {
    use super::*;
    use std::sync::Mutex;

    static GUARD: Mutex<()> = Mutex::new(());

    /// Exact native ARM64 mirror of `boot.s` DTB pointer & header validation sequence.
    /// Returns `dtb_addr` cleanly when valid, or `0` (representing `.Ldtb_corrupted_panic` halt).
    #[cfg(target_arch = "aarch64")]
    fn boot_s_validate_dtb_ptr(ptr: usize) -> usize {
        let out: u64;
        unsafe {
            core::arch::asm!(
                "mov x0, {in_ptr}",
                "cbz x0, 1f",
                "mov x1, #0x1000",
                "cmp x0, x1",
                "b.lo 1f",
                "lsr x1, x0, #48",
                "cbnz x1, 1f",
                "tst x0, #0x3",
                "b.ne 1f",
                "ldr w1, [x0, #0]",
                "rev w1, w1",
                "ldr w2, =0xd00dfeed",
                "cmp w1, w2",
                "b.ne 1f",
                "ldr w1, [x0, #4]",
                "rev w1, w1",
                "cmp w1, #40",
                "b.lo 1f",
                "movz w2, #0x100, lsl #16",
                "cmp w1, w2",
                "b.hi 1f",
                "ldr w2, [x0, #8]",
                "rev w2, w2",
                "cmp w2, #40",
                "b.lo 1f",
                "cmp w2, w1",
                "b.hs 1f",
                "ldr w3, [x0, #12]",
                "rev w3, w3",
                "cmp w3, #40",
                "b.lo 1f",
                "cmp w3, w1",
                "b.hs 1f",
                "ldr w4, [x0, #32]",
                "rev w4, w4",
                "add x5, x3, x4",
                "cmp x5, x1",
                "b.hi 1f",
                "ldr w4, [x0, #36]",
                "rev w4, w4",
                "add x5, x2, x4",
                "cmp x5, x1",
                "b.hi 1f",
                "b 2f",
                "1:",
                "mov x0, xzr",
                "2:",
                "mov {res}, x0",
                in_ptr = in(reg) ptr as u64,
                res = out(reg) out,
                out("x0") _, out("x1") _, out("x2") _, out("x3") _, out("x4") _, out("x5") _,
            );
        }
        out as usize
    }

    fn make_valid_qemu_dtb() -> Vec<u8> {
        let mut buf = vec![0u8; 128];
        buf[0..4].copy_from_slice(&0xd00d_feedu32.to_be_bytes());
        buf[4..8].copy_from_slice(&128u32.to_be_bytes()); // totalsize
        buf[8..12].copy_from_slice(&40u32.to_be_bytes()); // off_dt_struct
        buf[12..16].copy_from_slice(&96u32.to_be_bytes()); // off_dt_strings
        buf[32..36].copy_from_slice(&32u32.to_be_bytes()); // size_dt_strings (96+32=128)
        buf[36..40].copy_from_slice(&56u32.to_be_bytes()); // size_dt_struct (40+56=96)
        buf
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn test_a_boot_dtb_validation_qemu_hanoip_and_rejections() {
        // 1. Valid synthetic QEMU virt DTB
        let qemu_dtb = make_valid_qemu_dtb();
        let qemu_ptr = qemu_dtb.as_ptr() as usize;
        assert_eq!(boot_s_validate_dtb_ptr(qemu_ptr), qemu_ptr);

        // 2. Real Moto G60 SM7150 DTB (`tools/hanoip_assets/hanoip.dtb`, aligned to 8 bytes)
        let raw_hanoip = include_bytes!("../tools/hanoip_assets/hanoip.dtb");
        let mut aligned_hanoip = vec![0u64; (raw_hanoip.len() + 7) / 8];
        unsafe {
            core::ptr::copy_nonoverlapping(
                raw_hanoip.as_ptr(),
                aligned_hanoip.as_mut_ptr() as *mut u8,
                raw_hanoip.len(),
            );
        }
        let hanoip_ptr = aligned_hanoip.as_ptr() as usize;
        assert_eq!(boot_s_validate_dtb_ptr(hanoip_ptr), hanoip_ptr);

        // 3. Null pointer -> halt
        assert_eq!(boot_s_validate_dtb_ptr(0), 0);

        // 4. Low invalid / kernel high-half / misaligned pointers -> halt without dereference
        assert_eq!(boot_s_validate_dtb_ptr(0x200), 0);
        assert_eq!(boot_s_validate_dtb_ptr(0xFFFF_8000_81F0_0000), 0);
        assert_eq!(boot_s_validate_dtb_ptr(qemu_ptr + 1), 0);
        assert_eq!(boot_s_validate_dtb_ptr(qemu_ptr + 2), 0);

        // 5. Invalid magic -> halt
        let mut bad_magic = make_valid_qemu_dtb();
        bad_magic[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_be_bytes());
        assert_eq!(boot_s_validate_dtb_ptr(bad_magic.as_ptr() as usize), 0);

        // 6. Invalid totalsize (< 40 and > 16 MiB) -> halt
        let mut tiny = make_valid_qemu_dtb();
        tiny[4..8].copy_from_slice(&32u32.to_be_bytes());
        assert_eq!(boot_s_validate_dtb_ptr(tiny.as_ptr() as usize), 0);

        let mut huge = make_valid_qemu_dtb();
        huge[4..8].copy_from_slice(&0x0100_0004u32.to_be_bytes());
        assert_eq!(boot_s_validate_dtb_ptr(huge.as_ptr() as usize), 0);

        // 7. Out-of-range structure / string offsets & overflow -> halt
        let mut bad_struct = make_valid_qemu_dtb();
        bad_struct[8..12].copy_from_slice(&200u32.to_be_bytes());
        assert_eq!(boot_s_validate_dtb_ptr(bad_struct.as_ptr() as usize), 0);

        let mut bad_str_wrap = make_valid_qemu_dtb();
        bad_str_wrap[32..36].copy_from_slice(&64u32.to_be_bytes()); // 96 + 64 = 160 > 128
        assert_eq!(boot_s_validate_dtb_ptr(bad_str_wrap.as_ptr() as usize), 0);
    }

    #[test]
    fn test_b_panic_daif_masking_recursion_guard_and_no_usb_dep() {
        let _g = GUARD.lock().unwrap();
        let mut dram = [0u8; host_ramoops::RAMOOPS_HEADER_BYTES + host_ramoops::RAMOOPS_RING_BYTES];
        let _ = host_ramoops::parse_and_reset_backing_for_test(&mut dram);
        panic::reset_panic_state_for_test();
        assert!(!panic::panic_daif_masked());

        assert!(panic::begin_panic_diagnostics("PANIC", "mm.rs:42", "first panic"));
        assert!(panic::panic_daif_masked());
        assert_eq!(panic::panic_depth(), 1);

        // Repeated / recursive panic attempt must short-circuit cleanly without overwriting/spinning
        assert!(!panic::begin_panic_diagnostics("PANIC", "mm.rs:99", "recursive panic"));
        assert_eq!(panic::panic_depth(), 2);

        let mut out = [0u8; 512];
        let (_, n) = host_ramoops::copy_last_kmsg(&mut out);
        let text = core::str::from_utf8(&out[..n]).unwrap();
        assert!(text.contains("first panic"));
        assert!(!text.contains("recursive panic"));
    }
}

//! Structured Panic & Exception Reporting for IndK
//! Implements INV-BOOT-004: Unexpected early exceptions trigger formatted serial panic.

use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use crate::arch::ExceptionContext;

const UART0_BASE: usize = 0x09000000;
const PLATFORM: &str = env!("INDK_PLATFORM");
const FB_PRIMARY: usize = 0x9c00_0000;
const FB_SECONDARY: usize = 0x9d00_0000;
const FB_WIDTH: usize = 1080;
const FB_BANNER_HEIGHT: usize = 240;

static PANIC_FB_GUARD: AtomicBool = AtomicBool::new(false);
static PANIC_DAIF_MASKED: AtomicBool = AtomicBool::new(false);
static PANIC_DEPTH: AtomicU32 = AtomicU32::new(0);

/// Mask Debug, SError, IRQ, and FIQ interrupts immediately on panic/exception entry (`M1-B`).
/// Never touches blocking locks or allocates heap memory.
#[inline(always)]
pub fn mask_all_interrupts_on_panic() {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    // SAFETY: Running at EL1 inside fatal panic/exception path; masks DAIF (0xF) to block IRQ re-entry.
    unsafe {
        core::arch::asm!("msr daifset, #0xf", "isb", options(nostack, preserves_flags));
    }
    PANIC_DAIF_MASKED.store(true, Ordering::SeqCst);
}

#[inline]
pub fn panic_daif_masked() -> bool {
    PANIC_DAIF_MASKED.load(Ordering::Acquire)
}

#[inline]
pub fn panic_depth() -> u32 {
    PANIC_DEPTH.load(Ordering::Acquire)
}

/// Core non-blocking, interrupt-masked panic diagnostic path (shared across runtime & host tests).
/// Enforces bounded recursion protection (`depth == 0`) so nested faults never spin/re-enter.
pub fn begin_panic_diagnostics(tag: &str, loc: &str, msg: &str) -> bool {
    mask_all_interrupts_on_panic();
    let prev_depth = PANIC_DEPTH.fetch_add(1, Ordering::AcqRel);
    if prev_depth > 0 {
        return false;
    }
    crate::logger::emit_panic_line(tag, msg);
    crate::hal::platform::ramoops::record_panic_with_type(
        crate::hal::platform::ramoops::RamoopsRecordType::Panic,
        loc,
        msg,
    );
    true
}

#[cfg(test)]
pub fn reset_panic_state_for_test() {
    PANIC_FB_GUARD.store(false, Ordering::SeqCst);
    PANIC_DAIF_MASKED.store(false, Ordering::SeqCst);
    PANIC_DEPTH.store(0, Ordering::SeqCst);
}

/// Direct raw UART byte writer for early panic reporting before console driver
pub struct EarlyUart;

impl EarlyUart {
    #[inline(always)]
    pub fn write_byte(b: u8) {
        if PLATFORM == "hanoip" {
            // Physical Qualcomm SM7150 has no PL011 UART at 0x09000000.
            // Writing to unmapped address would cause recursive hardware exception trap.
            return;
        }
        unsafe {
            let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(UART0_BASE);
            core::ptr::write_volatile(ptr, b);
        }
    }

    pub fn write_str(s: &str) {
        for b in s.bytes() {
            if b == b'\n' {
                Self::write_byte(b'\r');
            }
            Self::write_byte(b);
        }
    }

    pub fn write_hex_u64(mut val: u64) {
        Self::write_str("0x");
        if val == 0 {
            Self::write_byte(b'0');
            return;
        }
        let hex_chars = b"0123456789abcdef";
        let mut buf = [0u8; 16];
        let mut i = 0;
        while val > 0 && i < 16 {
            buf[i] = hex_chars[(val & 0xf) as usize];
            val >>= 4;
            i += 1;
        }
        while i > 0 {
            i -= 1;
            Self::write_byte(buf[i]);
        }
    }
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
unsafe fn can_write_va(va: usize) -> bool {
    let par: u64;
    core::arch::asm!(
        "at s1e1w, {va}",
        "isb",
        "mrs {par}, par_el1",
        va = in(reg) va,
        par = out(reg) par,
        options(nostack)
    );
    (par & 1) == 0
}

#[cfg(not(target_arch = "aarch64"))]
#[inline(always)]
unsafe fn can_write_va(_va: usize) -> bool {
    false
}

/// Resolve a framebuffer base address safely for the current MMU state.
/// Verifies both the start and end of the diagnostic banner via `AT S1E1W` when
/// MMU is active so panic output never triggers a recursive translation fault.
unsafe fn safe_fb_ptr(fb_phys: usize) -> Option<*mut u32> {
    if !crate::mm::page_table::is_mmu_enabled() {
        return Some(fb_phys as *mut u32);
    }
    let span_last = (FB_WIDTH * FB_BANNER_HEIGHT - 1) * core::mem::size_of::<u32>();
    let hi_va = crate::mm::PHYS_DIRECT_MAP.wrapping_add(fb_phys);
    if can_write_va(hi_va) && can_write_va(hi_va.wrapping_add(span_last)) {
        return Some(hi_va as *mut u32);
    }
    if can_write_va(fb_phys) && can_write_va(fb_phys.wrapping_add(span_last)) {
        return Some(fb_phys as *mut u32);
    }
    None
}

#[inline(always)]
fn panic_glyph(c: u8) -> [u8; 8] {
    let uc = if c >= b'a' && c <= b'z' { c - b'a' + b'A' } else { c };
    match uc {
        b'0' => [0x3C, 0x66, 0x6E, 0x76, 0x66, 0x66, 0x3C, 0x00],
        b'1' => [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00],
        b'2' => [0x3C, 0x66, 0x06, 0x0C, 0x18, 0x30, 0x7E, 0x00],
        b'3' => [0x3C, 0x66, 0x06, 0x1C, 0x06, 0x66, 0x3C, 0x00],
        b'4' => [0x0C, 0x1C, 0x3C, 0x6C, 0xFE, 0x0C, 0x0C, 0x00],
        b'5' => [0x7E, 0x60, 0x7C, 0x06, 0x06, 0x66, 0x3C, 0x00],
        b'6' => [0x3C, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'7' => [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x00],
        b'8' => [0x3C, 0x66, 0x66, 0x3C, 0x66, 0x66, 0x3C, 0x00],
        b'9' => [0x3C, 0x66, 0x66, 0x3E, 0x06, 0x0C, 0x38, 0x00],
        b'A' => [0x18, 0x3C, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x00],
        b'B' => [0x7C, 0x66, 0x66, 0x7C, 0x66, 0x66, 0x7C, 0x00],
        b'C' => [0x3C, 0x66, 0x60, 0x60, 0x60, 0x66, 0x3C, 0x00],
        b'D' => [0x78, 0x6C, 0x66, 0x66, 0x66, 0x6C, 0x78, 0x00],
        b'E' => [0x7E, 0x60, 0x60, 0x7C, 0x60, 0x60, 0x7E, 0x00],
        b'F' => [0x7E, 0x60, 0x60, 0x7C, 0x60, 0x60, 0x60, 0x00],
        b'G' => [0x3C, 0x66, 0x60, 0x6E, 0x66, 0x66, 0x3E, 0x00],
        b'H' => [0x66, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00],
        b'I' => [0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        b'J' => [0x1E, 0x06, 0x06, 0x06, 0x66, 0x66, 0x3C, 0x00],
        b'K' => [0x66, 0x6C, 0x78, 0x70, 0x78, 0x6C, 0x66, 0x00],
        b'L' => [0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7E, 0x00],
        b'M' => [0x63, 0x77, 0x7F, 0x6B, 0x63, 0x63, 0x63, 0x00],
        b'N' => [0x66, 0x76, 0x7E, 0x7E, 0x6E, 0x66, 0x66, 0x00],
        b'O' => [0x3C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'P' => [0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0x00],
        b'Q' => [0x3C, 0x66, 0x66, 0x66, 0x6A, 0x6C, 0x36, 0x00],
        b'R' => [0x7C, 0x66, 0x66, 0x7C, 0x78, 0x6C, 0x66, 0x00],
        b'S' => [0x3C, 0x66, 0x60, 0x3C, 0x06, 0x66, 0x3C, 0x00],
        b'T' => [0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'U' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'V' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x00],
        b'W' => [0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x00],
        b'X' => [0x66, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0x66, 0x00],
        b'Y' => [0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x18, 0x00],
        b'Z' => [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x7E, 0x00],
        b':' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
        b'.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
        b',' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30],
        b'/' => [0x02, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x40, 0x00],
        b'_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00],
        b'-' => [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00],
        b'+' => [0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00],
        b'=' => [0x00, 0x00, 0x7E, 0x00, 0x7E, 0x00, 0x00, 0x00],
        b'(' => [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00],
        b')' => [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00],
        b'!' => [0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00],
        b' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        _ => [0x00, 0x00, 0x00, 0x18, 0x00, 0x00, 0x00, 0x00],
    }
}

struct PanicBuf {
    buf: [u8; 192],
    len: usize,
}

impl PanicBuf {
    const fn new() -> Self {
        Self {
            buf: [0; 192],
            len: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl core::fmt::Write for PanicBuf {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &b in s.as_bytes() {
            if self.len >= self.buf.len() {
                break;
            }
            self.buf[self.len] = if b == b'\n' || b == b'\r' { b' ' } else { b };
            self.len += 1;
        }
        Ok(())
    }
}

unsafe fn panic_fill_rect(fb: *mut u32, x: usize, y: usize, w: usize, h: usize, color: u32) {
    if x >= FB_WIDTH || y >= FB_BANNER_HEIGHT || w == 0 || h == 0 {
        return;
    }
    let x_end = core::cmp::min(x + w, FB_WIDTH);
    let y_end = core::cmp::min(y + h, FB_BANNER_HEIGHT);
    for row in y..y_end {
        let row_off = row * FB_WIDTH;
        for col in x..x_end {
            core::ptr::write_volatile(fb.add(row_off + col), color);
        }
    }
}

unsafe fn panic_draw_text(fb: *mut u32, x: usize, y: usize, bytes: &[u8], color: u32, scale: usize) {
    let mut cx = x;
    for &b in bytes {
        let glyph = panic_glyph(b);
        for (row, &bits) in glyph.iter().enumerate() {
            if bits == 0 {
                continue;
            }
            for col in 0..8 {
                if (bits & (0x80 >> col)) != 0 {
                    panic_fill_rect(fb, cx + col * scale, y + row * scale, scale, scale, color);
                }
            }
        }
        cx += 8 * scale + scale;
    }
}

fn fmt_reg_line(label: &[u8; 5], val: u64, out: &mut [u8; 23]) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out[0..5].copy_from_slice(label);
    out[5] = b'0';
    out[6] = b'X';
    for idx in 0..16 {
        let nibble = ((val >> ((15 - idx) * 4)) & 0xF) as usize;
        out[7 + idx] = HEX[nibble];
    }
}

unsafe fn draw_exception_banner(fb: *mut u32, ctx: &ExceptionContext) {
    panic_fill_rect(fb, 0, 0, FB_WIDTH, FB_BANNER_HEIGHT - 4, 0xFF8B_0025);
    panic_fill_rect(fb, 0, FB_BANNER_HEIGHT - 4, FB_WIDTH, 4, 0xFFFF_D166);
    panic_draw_text(fb, 32, 18, b"INDK SYNC EXCEPTION", 0xFFFF_FFFF, 3);

    let mut line = [b' '; 23];
    fmt_reg_line(b"ID : ", ctx.exception_id, &mut line);
    panic_draw_text(fb, 32, 62, &line, 0xFFFF_D166, 3);

    fmt_reg_line(b"ELR: ", ctx.elr_el1, &mut line);
    panic_draw_text(fb, 32, 102, &line, 0xFFFF_FFFF, 3);

    fmt_reg_line(b"ESR: ", ctx.esr_el1, &mut line);
    panic_draw_text(fb, 32, 142, &line, 0xFFFF_FFFF, 3);

    fmt_reg_line(b"FAR: ", ctx.far_el1, &mut line);
    panic_draw_text(fb, 32, 182, &line, 0xFFFF_D166, 3);
}

pub fn format_exception_panic_line<'a>(ctx: &ExceptionContext, buf: &'a mut [u8; 192]) -> &'a str {
    let mut pb = PanicBuf::new();
    let _ = core::fmt::write(
        &mut pb,
        format_args!(
            "VEC={:#x} ELR={:#x} ESR={:#x} FAR={:#x} SP={:#x} LR={:#x}",
            ctx.exception_id, ctx.elr_el1, ctx.esr_el1, ctx.far_el1, ctx.sp, ctx.lr
        ),
    );
    let n = pb.len.min(buf.len());
    buf[..n].copy_from_slice(&pb.buf[..n]);
    core::str::from_utf8(&buf[..n]).unwrap_or("EXC")
}

/// Structured panic called when an AArch64 hardware exception fires unexpectedly
pub fn panic_exception(ctx: &ExceptionContext) -> ! {
    mask_all_interrupts_on_panic();
    let mut exc_buf = [0u8; 192];
    let exc_line = format_exception_panic_line(ctx, &mut exc_buf);
    if PANIC_DEPTH.fetch_add(1, Ordering::AcqRel) == 0 {
        crate::logger::emit_panic_line("EXC", exc_line);
        crate::hal::platform::ramoops::record_panic_with_type(
            crate::hal::platform::ramoops::RamoopsRecordType::Exception,
            "EXC_TRAP",
            exc_line,
        );

        EarlyUart::write_str("\n==================================================\n");
        EarlyUart::write_str(" [PANIC] IndK Hardware Exception Trap! (INV-BOOT-004)\n");
        EarlyUart::write_str("==================================================\n");

        EarlyUart::write_str(" Vector ID:  ");
        EarlyUart::write_hex_u64(ctx.exception_id);
        EarlyUart::write_str("\n Fault PC:   ");
        EarlyUart::write_hex_u64(ctx.elr_el1);
        EarlyUart::write_str("\n Fault Addr: ");
        EarlyUart::write_hex_u64(ctx.far_el1);
        EarlyUart::write_str("\n Syndrome:   ");
        EarlyUart::write_hex_u64(ctx.esr_el1);
        EarlyUart::write_str("\n SPSR_EL1:   ");
        EarlyUart::write_hex_u64(ctx.spsr_el1);
        EarlyUart::write_str("\n Stack SP:   ");
        EarlyUart::write_hex_u64(ctx.sp);
        EarlyUart::write_str("\n Link Reg:   ");
        EarlyUart::write_hex_u64(ctx.lr);
        EarlyUart::write_str("\n--------------------------------------------------\n");
        EarlyUart::write_str(" Halting CPU core (DAIF masked).\n");
        EarlyUart::write_str("==================================================\n");

        if PLATFORM == "hanoip" && !PANIC_FB_GUARD.swap(true, Ordering::SeqCst) {
            unsafe {
                for &fb_phys in &[FB_PRIMARY, FB_SECONDARY] {
                    if let Some(fb_ptr) = safe_fb_ptr(fb_phys) {
                        draw_exception_banner(fb_ptr, ctx);
                    }
                }
            }
        }
    }

    loop {
        #[cfg(all(not(test), target_arch = "aarch64"))]
        // SAFETY: DAIF is masked above; halt safely without returning or re-enabling interrupts.
        unsafe {
            core::arch::asm!("wfe", options(nostack, preserves_flags));
        }
        #[cfg(any(test, not(target_arch = "aarch64")))]
        core::hint::spin_loop();
    }
}


/// Standard Rust panic handler
#[cfg(not(test))]
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    mask_all_interrupts_on_panic();

    let mut loc_buf = PanicBuf::new();
    if let Some(loc) = info.location() {
        let f = loc.file();
        let tail = if f.len() > 40 { &f[f.len() - 40..] } else { f };
        let _ = core::fmt::write(&mut loc_buf, format_args!("LOC: {}:{}", tail, loc.line()));
    } else {
        let _ = core::fmt::write(&mut loc_buf, format_args!("LOC: UNKNOWN"));
    }
    let mut msg_buf = PanicBuf::new();
    let _ = core::fmt::write(&mut msg_buf, format_args!("MSG: {}", info.message()));

    let ls = core::str::from_utf8(loc_buf.as_bytes()).unwrap_or("LOC: INVALID");
    let ms = core::str::from_utf8(msg_buf.as_bytes()).unwrap_or("MSG: INVALID");
    if begin_panic_diagnostics("PANIC", ls, ms) {
        EarlyUart::write_str("\n==================================================\n");
        EarlyUart::write_str(" [PANIC] IndK Kernel Panic! (DAIF masked)\n");
        EarlyUart::write_str("==================================================\n");

        if let Some(loc) = info.location() {
            EarlyUart::write_str(" Location: ");
            EarlyUart::write_str(loc.file());
            EarlyUart::write_str(":");
            EarlyUart::write_hex_u64(loc.line() as u64);
            EarlyUart::write_str("\n");
        }

        EarlyUart::write_str(" Message:  ");
        let msg = info.message();
        EarlyUart::write_str(msg.as_str().unwrap_or("structured panic payload"));
        EarlyUart::write_str("\n--------------------------------------------------\n");
        EarlyUart::write_str(" System halted.\n");
        EarlyUart::write_str("==================================================\n");

        // Visual hardware panic alert on physical screen (0x9c000000 / 0x9d000000)
        if PLATFORM == "hanoip" && !PANIC_FB_GUARD.swap(true, Ordering::SeqCst) {
            let mb = msg_buf.as_bytes();
            let m1 = &mb[..mb.len().min(54)];
            let m2 = if mb.len() > 54 { &mb[54..mb.len().min(108)] } else { &[] };
            let m3 = if mb.len() > 108 { &mb[108..mb.len().min(162)] } else { &[] };

            unsafe {
                for &fb_phys in &[FB_PRIMARY, FB_SECONDARY] {
                    if let Some(fb_ptr) = safe_fb_ptr(fb_phys) {
                        panic_fill_rect(fb_ptr, 0, 0, FB_WIDTH, FB_BANNER_HEIGHT - 4, 0xFF8B_0025);
                        panic_fill_rect(fb_ptr, 0, FB_BANNER_HEIGHT - 4, FB_WIDTH, 4, 0xFFFF_D166);
                        panic_draw_text(fb_ptr, 32, 18, b"INDK KERNEL PANIC", 0xFFFF_FFFF, 3);
                        panic_draw_text(fb_ptr, 32, 62, loc_buf.as_bytes(), 0xFFFF_D166, 2);
                        panic_draw_text(fb_ptr, 32, 96, m1, 0xFFFF_FFFF, 2);
                        if !m2.is_empty() {
                            panic_draw_text(fb_ptr, 32, 126, m2, 0xFFFF_FFFF, 2);
                        }
                        if !m3.is_empty() {
                            panic_draw_text(fb_ptr, 32, 156, m3, 0xFFFF_D166, 2);
                        }
                    }
                }
            }
        }
    }

    loop {
        #[cfg(all(not(test), target_arch = "aarch64"))]
        // SAFETY: DAIF is masked above; halt safely without returning or re-enabling interrupts.
        unsafe {
            core::arch::asm!("wfe", options(nostack, preserves_flags));
        }
        #[cfg(any(test, not(target_arch = "aarch64")))]
        core::hint::spin_loop();
    }
}

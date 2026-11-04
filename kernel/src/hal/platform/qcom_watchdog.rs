//! Qualcomm APCS Hardware Watchdog Driver for SM7150 / Moto G60 (hanoip)
//!
//! Architectural Invariants:
//! - Physical MMIO Base: 0x17C1_0000 (size: 0x1000)
//! - APCS TMR Register Layout (matching Linux drivers/watchdog/qcom-wdt.c):
//!   - WDT_RST       = 0x38 (write 1 to kick/pet watchdog counter)
//!   - WDT_EN        = 0x40 (write 0 to disable, 1 to enable)
//!   - WDT_STS       = 0x44 (status flags)
//!   - WDT_BARK_TIME = 0x4C (bark timeout)
//!   - WDT_BITE_TIME = 0x5C (bite hard reset timeout)
//!
//! On ABL boot handover (`fastboot boot`), Motorola ABL leaves the APCS hardware
//! watchdog armed with a ~5-second bite countdown. If not disabled or periodically
//! petted, the hardware asserts an SoC PMIC reset, rebooting back into stock Android.

pub const KERNEL_HANOIP_WDT_BASE: u64 = 0x17C1_0000;
pub const WDT_RST_OFFSET: usize = 0x38;
pub const WDT_EN_OFFSET: usize = 0x40;
pub const WDT_STS_OFFSET: usize = 0x44;
pub const WDT_BARK_TIME_OFFSET: usize = 0x4C;
pub const WDT_BITE_TIME_OFFSET: usize = 0x5C;

/// Disables and resets the hardware watchdog using physical MMIO addressing.
///
/// SAFETY: Must only be called during early bootstrap when physical memory
/// is directly accessible before MMU activation or in identity mapping.
pub unsafe fn early_disable_physical() {
    let en_ptr = (KERNEL_HANOIP_WDT_BASE as usize + WDT_EN_OFFSET) as *mut u32;
    let rst_ptr = (KERNEL_HANOIP_WDT_BASE as usize + WDT_RST_OFFSET) as *mut u32;
    core::ptr::write_volatile(en_ptr, 0);
    core::ptr::write_volatile(rst_ptr, 1);
    core::arch::asm!("dsb ish", options(nostack));
}

/// Kicks/pets the hardware watchdog using physical MMIO addressing.
///
/// SAFETY: Must only be called during early bootstrap when physical memory
/// is directly accessible before MMU activation.
pub unsafe fn early_pet_physical() {
    let rst_ptr = (KERNEL_HANOIP_WDT_BASE as usize + WDT_RST_OFFSET) as *mut u32;
    core::ptr::write_volatile(rst_ptr, 1);
    core::arch::asm!("dsb ish", options(nostack));
}

/// Disables the hardware watchdog using higher-half direct map addressing (TTBR1_EL1).
pub fn disable() {
    if crate::PLATFORM == "hanoip" {
        unsafe {
            let base = crate::mm::PHYS_DIRECT_MAP + KERNEL_HANOIP_WDT_BASE as usize;
            let en_ptr = (base + WDT_EN_OFFSET) as *mut u32;
            let rst_ptr = (base + WDT_RST_OFFSET) as *mut u32;
            core::ptr::write_volatile(en_ptr, 0);
            core::ptr::write_volatile(rst_ptr, 1);
            core::arch::asm!("dsb ish", options(nostack));
        }
    }
}

/// Kicks/pets the hardware watchdog using higher-half direct map addressing (TTBR1_EL1).
///
/// Writing 1 to WDT_RST reloads the countdown timer to its maximum bite value.
#[inline(always)]
pub fn pet() {
    if crate::PLATFORM == "hanoip" {
        unsafe {
            let base = crate::mm::PHYS_DIRECT_MAP + KERNEL_HANOIP_WDT_BASE as usize;
            let rst_ptr = (base + WDT_RST_OFFSET) as *mut u32;
            core::ptr::write_volatile(rst_ptr, 1);
            core::arch::asm!("dsb ish", options(nostack));
        }
    }
}

/// Reads current watchdog status: (enable, status flags, bite time).
pub fn status() -> (u32, u32, u32) {
    if crate::PLATFORM == "hanoip" {
        unsafe {
            let base = crate::mm::PHYS_DIRECT_MAP + KERNEL_HANOIP_WDT_BASE as usize;
            let en_ptr = (base + WDT_EN_OFFSET) as *const u32;
            let sts_ptr = (base + WDT_STS_OFFSET) as *const u32;
            let bite_ptr = (base + WDT_BITE_TIME_OFFSET) as *const u32;
            (
                core::ptr::read_volatile(en_ptr),
                core::ptr::read_volatile(sts_ptr),
                core::ptr::read_volatile(bite_ptr),
            )
        }
    } else {
        (0, 0, 0)
    }
}


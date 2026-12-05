//! Qualcomm SM7150 SDHCI2 (`sdhci@8804000`, External microSD Slot) Read-Only Probe & Card Detect.
//!
//! Hardware evidence from `tools/hanoip_assets/hanoip.dts` & `linux_ref/gcc-sm7150.c`:
//! - Base physical MMIO: `0x0880_4000` (`HANOIP_SDHCI2_BASE`, mapped in `map_common_hanoip_mmio()`)
//! - Clocks: `gcc_sdcc2_ahb_clk` (`GCC + 0x14008`), `gcc_sdcc2_apps_clk` (`GCC + 0x14004`, RCG2 `0x1400C`)
//! - `stock_dump/dmesg_clean.txt:786`: `mmc0: SDHCI controller on 8804000.sdhci`

#![allow(dead_code)]

use crate::hal::platform::hanoip_resources::{
    enable_managed_clock, is_gcc_full_mapped, is_sdhci2_mapped, record_device_state, ClockId,
    DeviceId, DeviceLifecycle, HANOIP_GCC_FULL_BASE, HANOIP_SDHCI2_BASE,
};
use crate::sync::Spinlock;

const GCC_SDCC2_APPS_CMD_RCGR: usize = HANOIP_GCC_FULL_BASE + 0x1400C;
const GCC_SDCC2_APPS_CFG_RCGR: usize = HANOIP_GCC_FULL_BASE + 0x14010;
const GCC_SDCC2_APPS_M_REG: usize = HANOIP_GCC_FULL_BASE + 0x14014;
const GCC_SDCC2_APPS_N_REG: usize = HANOIP_GCC_FULL_BASE + 0x14018;
const GCC_SDCC2_APPS_D_REG: usize = HANOIP_GCC_FULL_BASE + 0x1401C;

const SDHCI_PRESENT_STATE: usize = 0x0024;
const SDHCI_HOST_CONTROL: usize = 0x0028;
const SDHCI_CLOCK_CONTROL: usize = 0x002C;
const SDHCI_SOFTWARE_RESET: usize = 0x002F;
const SDHCI_CAPABILITIES_LO: usize = 0x0040;
const SDHCI_CAPABILITIES_HI: usize = 0x0044;
const SDHCI_HOST_VERSION: usize = 0x00FC; // 16-bit at +0xFE

const PSTATE_CARD_INSERTED: u32 = 1 << 16;
const PSTATE_CARD_STABLE: u32 = 1 << 17;
const PSTATE_CD_PIN_LEVEL: u32 = 1 << 18;
const PSTATE_WP_PIN_LEVEL: u32 = 1 << 19;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sdhci2Report {
    pub probed: bool,
    pub clocks_on: bool,
    pub spec_version: u8,
    pub vendor_version: u8,
    pub caps_lo: u32,
    pub caps_hi: u32,
    pub present_state: u32,
    pub card_inserted: bool,
    pub card_stable: bool,
    pub status_label: &'static str,
}

impl Sdhci2Report {
    pub const fn empty() -> Self {
        Self {
            probed: false,
            clocks_on: false,
            spec_version: 0,
            vendor_version: 0,
            caps_lo: 0,
            caps_hi: 0,
            present_state: 0,
            card_inserted: false,
            card_stable: false,
            status_label: "UNPROBED",
        }
    }
}

pub const fn decode_present_state(pstate: u32) -> (bool, bool, bool) {
    let inserted = (pstate & PSTATE_CARD_INSERTED) != 0;
    let stable = (pstate & PSTATE_CARD_STABLE) != 0;
    let cd_level = (pstate & PSTATE_CD_PIN_LEVEL) != 0;
    (inserted, stable, cd_level)
}

static SDHCI2_REPORT: Spinlock<Sdhci2Report> = Spinlock::new(Sdhci2Report::empty());

pub fn report() -> Sdhci2Report {
    *SDHCI2_REPORT.lock()
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_read32(phys: usize) -> u32 {
    core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32)
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_write32(phys: usize, val: u32) {
    core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *mut u32, val);
}

#[cfg(not(test))]
fn configure_sdcc2_400khz_root_clk() {
    // From `gcc-sm7150.c` `ftbl_gcc_sdcc2_apps_clk_src`: F(400000, P_BI_TCXO, 12, 1, 4)
    // HID_DIV = 2*12 - 1 = 23 = 0x17; SRC = 0 (BI_TCXO); MODE = 2 (dual-edge)
    unsafe {
        mmio_write32(GCC_SDCC2_APPS_M_REG, 1);
        mmio_write32(GCC_SDCC2_APPS_N_REG, (!(4u32 - 1)) & 0xFF);
        mmio_write32(GCC_SDCC2_APPS_D_REG, (!4u32) & 0xFF);
        mmio_write32(GCC_SDCC2_APPS_CFG_RCGR, (2 << 12) | 0x17);
        mmio_write32(GCC_SDCC2_APPS_CMD_RCGR, 1);
        core::arch::asm!("dsb sy", "isb", options(nostack));
    }
    for _ in 0..1000 {
        if unsafe { mmio_read32(GCC_SDCC2_APPS_CMD_RCGR) & 1 } == 0 {
            break;
        }
        core::hint::spin_loop();
    }
}

#[cfg(not(test))]
pub fn probe_sdhci2() -> Sdhci2Report {
    let mut rep = Sdhci2Report::empty();
    rep.probed = true;

    if !is_gcc_full_mapped() || !is_sdhci2_mapped() {
        rep.status_label = "MMIO_UNMAPPED";
        record_device_state(DeviceId::SdHci, DeviceLifecycle::Unavailable, 1);
        *SDHCI2_REPORT.lock() = rep;
        return rep;
    }

    configure_sdcc2_400khz_root_clk();
    let ahb_ok = enable_managed_clock(ClockId::Sdhc2Ahb as u32).is_ok();
    let apps_ok = enable_managed_clock(ClockId::Sdhc2Apps as u32).is_ok();
    rep.clocks_on = ahb_ok && apps_ok;
    if !rep.clocks_on {
        rep.status_label = "CLK_TIMEOUT";
        record_device_state(DeviceId::SdHci, DeviceLifecycle::Error, 2);
        *SDHCI2_REPORT.lock() = rep;
        return rep;
    }

    let ver_word = unsafe { mmio_read32(HANOIP_SDHCI2_BASE + SDHCI_HOST_VERSION) };
    let host_ver = (ver_word >> 16) as u16;
    rep.spec_version = (host_ver & 0xFF) as u8;
    rep.vendor_version = (host_ver >> 8) as u8;
    rep.caps_lo = unsafe { mmio_read32(HANOIP_SDHCI2_BASE + SDHCI_CAPABILITIES_LO) };
    rep.caps_hi = unsafe { mmio_read32(HANOIP_SDHCI2_BASE + SDHCI_CAPABILITIES_HI) };

    let mut pstate = 0u32;
    for _ in 0..2000 {
        pstate = unsafe { mmio_read32(HANOIP_SDHCI2_BASE + SDHCI_PRESENT_STATE) };
        if (pstate & PSTATE_CARD_STABLE) != 0 {
            break;
        }
        core::hint::spin_loop();
    }
    rep.present_state = pstate;
    let (inserted, stable, _) = decode_present_state(pstate);
    rep.card_inserted = inserted;
    rep.card_stable = stable;
    rep.status_label = if inserted {
        "SDHCI2_CARD_INSERTED"
    } else {
        "SDHCI2_READY_EMPTY"
    };

    let code = ((rep.spec_version as u32) << 8) | if inserted { 1 } else { 0 };
    record_device_state(DeviceId::SdHci, DeviceLifecycle::Operational, code);
    *SDHCI2_REPORT.lock() = rep;
    rep
}

#[cfg(test)]
pub fn probe_sdhci2() -> Sdhci2Report {
    Sdhci2Report::empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdhci_present_state_decoder_separates_inserted_and_stable() {
        assert_eq!(decode_present_state(0), (false, false, false));
        assert_eq!(
            decode_present_state(PSTATE_CARD_INSERTED | PSTATE_CARD_STABLE | PSTATE_WP_PIN_LEVEL),
            (true, true, false)
        );
    }
}

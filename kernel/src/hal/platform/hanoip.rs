//! Qualcomm Hanoip (SM7150 / SM6225) Platform HAL Backend & SP-72/SP-73 Hardware Verification
//!
//! Constitutional References:
//! - REQ-HAL-102: Secondary backend architecture target (hanoip)
//! - REQ-HAL-103: Isolated behind standard trait interfaces; no driver cfg sprawl
//! - SP-72 (`INV-BOOT-001..003`, `REQ-PERF-107`): Boot-chain header proof & cold-boot latency
//! - SP-73 (`INV-CORE-HW-001..003`): Hardware GENI UART, GICv3/PDC, Timer, and DTB DRAM core

#[cfg(not(test))]
use crate::hal::traits::{
    ClockResetController, DmaAllocator, HalDevice, HalError, IrqController,
    PowerController, PowerState, RegisterAccess,
};
#[cfg(test)]
mod traits_shim {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HalError {
        InvalidOffset,
        InvalidIrq,
        DmaOutOfMemory,
        DmaAlignmentError,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum PowerState { Active, Standby }
    pub trait RegisterAccess {
        fn read_u8(&self, o: usize) -> Result<u8, HalError>;
        fn write_u8(&mut self, o: usize, v: u8) -> Result<(), HalError>;
        fn read_u32(&self, o: usize) -> Result<u32, HalError>;
        fn write_u32(&mut self, o: usize, v: u32) -> Result<(), HalError>;
        fn read_u64(&self, o: usize) -> Result<u64, HalError>;
        fn write_u64(&mut self, o: usize, v: u64) -> Result<(), HalError>;
        fn barrier(&self);
    }
    pub trait IrqController {
        fn enable_irq(&mut self, id: u32) -> Result<(), HalError>;
        fn disable_irq(&mut self, id: u32) -> Result<(), HalError>;
        fn ack_irq(&mut self) -> Result<u32, HalError>;
        fn eoi_irq(&mut self, id: u32) -> Result<(), HalError>;
        fn register_handler(&mut self, id: u32, h: u32) -> Result<(), HalError>;
    }
    pub trait DmaAllocator {
        fn allocate_coherent(&mut self, sz: usize, align: usize) -> Result<(u64, usize), HalError>;
        fn free_coherent(&mut self, p: u64, sz: usize) -> Result<(), HalError>;
        fn flush_cache(&self, p: u64, sz: usize) -> Result<(), HalError>;
        fn invalidate_cache(&self, p: u64, sz: usize) -> Result<(), HalError>;
    }
    pub trait ClockResetController {
        fn enable_clock(&mut self, id: u32) -> Result<(), HalError>;
        fn disable_clock(&mut self, id: u32) -> Result<(), HalError>;
        fn assert_reset(&mut self, id: u32) -> Result<(), HalError>;
        fn deassert_reset(&mut self, id: u32) -> Result<(), HalError>;
        fn get_frequency_hz(&self, id: u32) -> Result<u64, HalError>;
    }
    pub trait PowerController {
        fn set_domain_power(&mut self, d: u32, s: PowerState) -> Result<(), HalError>;
        fn get_domain_power(&self, d: u32) -> Result<PowerState, HalError>;
    }
    pub trait HalDevice {
        fn device_id(&self) -> u32;
        fn name(&self) -> &str;
        fn power_state(&self) -> PowerState;
        fn set_power_state(&mut self, s: PowerState) -> Result<(), HalError>;
        fn capabilities(&self) -> u32;
    }
}
#[cfg(not(test))]
use super::hanoip_resources as res;
#[cfg(test)]
mod res {
    use core::sync::atomic::{AtomicU64, Ordering};
    use super::{HalError, PowerState};

    #[repr(u32)]
    pub enum ClockId {
        Wrap0Se3Uart = 1,
        Usb30PrimMaster = 2,
    }

    static NEXT_TEST_DMA: AtomicU64 = AtomicU64::new(0x8800_0000);

    pub fn alloc_coherent_dma(size_bytes: usize, alignment: usize) -> Result<(u64, usize), HalError> {
        if size_bytes == 0 || alignment == 0 || !alignment.is_power_of_two() {
            return Err(HalError::DmaAlignmentError);
        }
        let aligned = (size_bytes + 4095) & !4095;
        let addr = NEXT_TEST_DMA.fetch_add(aligned as u64, Ordering::Relaxed);
        Ok((addr, aligned))
    }

    pub fn free_coherent_dma(_paddr: u64, _size_bytes: usize) -> Result<(), HalError> {
        Ok(())
    }

    pub fn clean_dcache_phys_range(_paddr: u64, _size_bytes: usize) -> Result<(), HalError> {
        Ok(())
    }

    pub fn flush_inv_dcache_phys_range(_paddr: u64, _size_bytes: usize) -> Result<(), HalError> {
        Ok(())
    }

    pub fn enable_managed_clock(_clock_id: u32) -> Result<(), HalError> {
        Ok(())
    }

    pub fn disable_managed_clock(_clock_id: u32) -> Result<(), HalError> {
        Ok(())
    }

    pub fn reset_managed_block(_reset_id: u32, _assert: bool) -> Result<(), HalError> {
        Ok(())
    }

    pub fn get_managed_clock_rate_hz(clock_id: u32) -> Result<u64, HalError> {
        if clock_id == ClockId::Wrap0Se3Uart as u32 {
            Ok(19_200_000)
        } else {
            Ok(100_000_000)
        }
    }

    pub fn set_managed_power_domain(_domain_id: u32, _state: PowerState) -> Result<(), HalError> {
        Ok(())
    }

    pub fn get_managed_power_domain(_domain_id: u32) -> Result<PowerState, HalError> {
        Ok(PowerState::Active)
    }

    pub fn deassert_ps_hold() {}
    pub fn arm_imem_reboot_bootloader() -> Result<(), HalError> {
        Ok(())
    }
    pub fn clear_imem_restart_reason() {}
}

#[cfg(test)]
use traits_shim::{
    ClockResetController, DmaAllocator, HalDevice, HalError, IrqController,
    PowerController, PowerState, RegisterAccess,
};

pub const HANOIP_UART_BASE: u64 = 0x0a88_0000; // Wrap1 SE8 debug UART (DT disabled on production SKU)
pub const HANOIP_UART_ACTIVE_BASE: u64 = 0x0088_c000; // Wrap0 SE3 HSUART (`status = "ok"` in Moto G60 DT)
pub const HANOIP_PDC_GIC_BASE: u64 = 0x17a0_0000; // ARM GIC-600 / GICv3
pub const HANOIP_PDC_BASE: u64 = 0x0b22_0000; // Qualcomm PDC (`qcom,pdc-sdmmagpie`)
pub const HANOIP_UFS_BASE: u64 = 0x01d8_4000; // Qualcomm UFSHCI 2.x/3.x Controller
pub const HANOIP_DMA_BASE: u64 = 0x8000_0000; // Qualcomm DDR System Pool

const SM7150_GCC_BASE: usize = 0x0010_0000;
const GCC_APCS_VOTE_1: usize = SM7150_GCC_BASE + 0x5200C;
const GCC_WRAP0_M_AHB_CBCR: usize = SM7150_GCC_BASE + 0x17004;
const GCC_WRAP0_S_AHB_CBCR: usize = SM7150_GCC_BASE + 0x17008;
const GCC_WRAP0_S3_CBCR: usize = SM7150_GCC_BASE + 0x173C0;
const GENI_FW_REVISION_RO: usize = 0x0068;
const SE_HW_PARAM_0: usize = 0x0E24;

#[cfg(not(test))]
extern "C" {
    static _start: u8;
}

/// Pure testable ARM64 Linux kernel image header validation (`_start` 64-byte header).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootImageHeaderSummary {
    pub text_offset: u64,
    pub image_size: u64,
    pub flags: u64,
    pub magic_arm64_ok: bool,
    pub granule_16k_flag_ok: bool,
    pub header_valid: bool,
}

pub fn inspect_arm64_header_bytes(hdr: &[u8; 64]) -> BootImageHeaderSummary {
    let text_offset = u64::from_le_bytes([
        hdr[0x08], hdr[0x09], hdr[0x0A], hdr[0x0B],
        hdr[0x0C], hdr[0x0D], hdr[0x0E], hdr[0x0F],
    ]);
    let image_size = u64::from_le_bytes([
        hdr[0x10], hdr[0x11], hdr[0x12], hdr[0x13],
        hdr[0x14], hdr[0x15], hdr[0x16], hdr[0x17],
    ]);
    let flags = u64::from_le_bytes([
        hdr[0x18], hdr[0x19], hdr[0x1A], hdr[0x1B],
        hdr[0x1C], hdr[0x1D], hdr[0x1E], hdr[0x1F],
    ]);
    let magic_arm64_ok = &hdr[0x38..0x3C] == b"ARM\x64";
    // Bits [2:1] == 0b10 selects 16 KB kernel page size in Linux ARM64 image header flags (`0x0c`).
    let granule_16k_flag_ok = ((flags >> 1) & 0x3) == 2;
    let header_valid = magic_arm64_ok && granule_16k_flag_ok && text_offset == 0x80000;
    BootImageHeaderSummary {
        text_offset,
        image_size,
        flags,
        magic_arm64_ok,
        granule_16k_flag_ok,
        header_valid,
    }
}

/// SP-72 Live Boot-Chain & Timing Verification Report.
#[derive(Debug, Clone, Copy)]
pub struct Sp72BootChainReport {
    pub header: BootImageHeaderSummary,
    pub entry_el: u8,
    pub current_el: u8,
    pub dtb_valid: bool,
    pub dtb_addr: usize,
    pub dtb_size: usize,
    pub entry_cntpct: u64,
    pub ready_cntpct: u64,
    pub cntfrq_hz: u64,
    pub cold_boot_us: u64,
    pub perf_budget_met: bool,
    pub verified: bool,
}

impl Sp72BootChainReport {
    pub const fn empty() -> Self {
        Self {
            header: BootImageHeaderSummary {
                text_offset: 0,
                image_size: 0,
                flags: 0,
                magic_arm64_ok: false,
                granule_16k_flag_ok: false,
                header_valid: false,
            },
            entry_el: 0,
            current_el: 0,
            dtb_valid: false,
            dtb_addr: 0,
            dtb_size: 0,
            entry_cntpct: 0,
            ready_cntpct: 0,
            cntfrq_hz: 0,
            cold_boot_us: 0,
            perf_budget_met: false,
            verified: false,
        }
    }
}

/// SP-73 Hardware Kernel Core Verification Report (GENI UART, GICv3, Timer, DTB DRAM).
#[derive(Debug, Clone, Copy)]
pub struct Sp73KernelCoreReport {
    pub active_uart_phys: u64,
    pub active_uart_dt_ok: bool,
    pub debug_uart_dt_ok: bool,
    pub uart_gcc_vote_reg: u32,
    pub uart_ahb_clocked: bool,
    pub uart_se_clocked: bool,
    pub uart_fw_rev: u32,
    pub uart_hw_param0: u32,
    pub gic_active: bool,
    pub timer_live: bool,
    pub dram_mb: usize,
    pub dram_banks: usize,
    pub alloc_locked_256mb: bool,
    pub verified: bool,
}

impl Sp73KernelCoreReport {
    pub const fn empty() -> Self {
        Self {
            active_uart_phys: 0,
            active_uart_dt_ok: false,
            debug_uart_dt_ok: false,
            uart_gcc_vote_reg: 0,
            uart_ahb_clocked: false,
            uart_se_clocked: false,
            uart_fw_rev: 0,
            uart_hw_param0: 0,
            gic_active: false,
            timer_live: false,
            dram_mb: 0,
            dram_banks: 0,
            alloc_locked_256mb: false,
            verified: false,
        }
    }
}

#[cfg(not(test))]
pub static mut SP72_REPORT: Sp72BootChainReport = Sp72BootChainReport::empty();
#[cfg(not(test))]
pub static mut SP73_REPORT: Sp73KernelCoreReport = Sp73KernelCoreReport::empty();

#[cfg(not(test))]
pub fn sp72_report() -> Sp72BootChainReport {
    unsafe { SP72_REPORT }
}

#[cfg(not(test))]
pub fn sp73_report() -> Sp73KernelCoreReport {
    unsafe { SP73_REPORT }
}

#[cfg(not(test))]
#[inline]
unsafe fn mmio_read_u32_phys(phys: usize) -> u32 {
    core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + phys) as *const u32)
}

/// Execute SP-72 boot-chain proof and cold-boot-to-interactive timing telemetry (`REQ-PERF-107`).
#[cfg(not(test))]
pub fn verify_sp72_boot_chain(ready_cntpct: u64) -> Sp72BootChainReport {
    let hdr_bytes = unsafe {
        let base = &_start as *const u8;
        let mut buf = [0u8; 64];
        for i in 0..64 {
            buf[i] = core::ptr::read_volatile(base.add(i));
        }
        buf
    };
    let header = inspect_arm64_header_bytes(&hdr_bytes);
    let entry_el = unsafe { ((crate::arch::aarch64::INDK_ENTRY_CURRENT_EL >> 2) & 0x3) as u8 };
    let entry_cntpct = unsafe { crate::arch::aarch64::INDK_ENTRY_CNTPCT_EL0 };
    let current_el = {
        let cel: u64;
        unsafe { core::arch::asm!("mrs {}, CurrentEL", out(reg) cel, options(nomem, nostack)); }
        ((cel >> 2) & 0x3) as u8
    };
    let cntfrq_hz = crate::drivers::timer::read_frequency();
    let delta = ready_cntpct.saturating_sub(entry_cntpct);
    let cold_boot_us = if cntfrq_hz > 0 {
        ((delta as u128).saturating_mul(1_000_000) / (cntfrq_hz as u128)) as u64
    } else {
        0
    };

    let (dtb_valid, dtb_addr, dtb_size) = {
        let inv = crate::mm::HARDWARE_INVENTORY.lock();
        (
            inv.dtb_status == crate::mm::DtbStatus::Valid,
            inv.dtb_addr,
            inv.dtb_size,
        )
    };
    let perf_budget_met = entry_cntpct > 0 && cold_boot_us > 0 && cold_boot_us < 2_000_000;
    let verified = header.header_valid && current_el == 1 && dtb_valid;

    let rep = Sp72BootChainReport {
        header,
        entry_el,
        current_el,
        dtb_valid,
        dtb_addr,
        dtb_size,
        entry_cntpct,
        ready_cntpct,
        cntfrq_hz,
        cold_boot_us,
        perf_budget_met,
        verified,
    };
    unsafe { SP72_REPORT = rep; }
    rep
}

/// Execute SP-73 kernel core hardware verification (UART, GICv3, Timer, DTB DRAM) safely read-only.
#[cfg(not(test))]
pub fn verify_sp73_kernel_core() -> Sp73KernelCoreReport {
    let mut rep = Sp73KernelCoreReport::empty();
    {
        let inv = crate::mm::HARDWARE_INVENTORY.lock();
        rep.dram_mb = (inv.dtb.total_ram_bytes / (1024 * 1024)) as usize;
        rep.dram_banks = inv.dtb.ram_bank_count;
        rep.alloc_locked_256mb = inv.allocator_window_size > 0
            && inv.allocator_window_size <= crate::mm::MAX_MANAGED_DRAM_WINDOW_BYTES
            && inv.direct_map_covers_allocator;
        for i in 0..inv.dtb.bus_node_count {
            let n = &inv.dtb.bus_nodes[i];
            if n.base == HANOIP_UART_ACTIVE_BASE {
                rep.active_uart_phys = n.base;
                rep.active_uart_dt_ok = n.status_ok;
            } else if n.base == HANOIP_UART_BASE {
                rep.debug_uart_dt_ok = n.status_ok;
            }
        }
    }

    // Read GCC Wrap0 clock status safely before ever touching GENI UART SE3 (0x0088_C000)
    unsafe {
        rep.uart_gcc_vote_reg = mmio_read_u32_phys(GCC_APCS_VOTE_1);
        let m_ahb_cbcr = mmio_read_u32_phys(GCC_WRAP0_M_AHB_CBCR);
        let s_ahb_cbcr = mmio_read_u32_phys(GCC_WRAP0_S_AHB_CBCR);
        let s3_cbcr = mmio_read_u32_phys(GCC_WRAP0_S3_CBCR);
        rep.uart_ahb_clocked = (m_ahb_cbcr & 0x8000_0000) == 0 && (s_ahb_cbcr & 0x8000_0000) == 0;
        rep.uart_se_clocked = (s3_cbcr & 0x8000_0000) == 0;
        if rep.uart_ahb_clocked && rep.active_uart_dt_ok {
            rep.uart_fw_rev = mmio_read_u32_phys(HANOIP_UART_ACTIVE_BASE as usize + GENI_FW_REVISION_RO);
            rep.uart_hw_param0 = mmio_read_u32_phys(HANOIP_UART_ACTIVE_BASE as usize + SE_HW_PARAM_0);
        }
    }

    {
        let g = crate::drivers::GICV3_REPORT.lock_irqsave();
        rep.gic_active = g.activated && g.gicr_wake_ok;
    }
    rep.timer_live = crate::interrupts::get_ticks() > 0 || crate::drivers::is_irq_dispatch_ready();
    rep.verified = rep.gic_active && rep.dram_mb >= 4096 && rep.alloc_locked_256mb && rep.active_uart_dt_ok;

    unsafe { SP73_REPORT = rep; }
    rep
}

/// Target MMIO register descriptor for Qualcomm Hanoip platform (mapped via TTBR1 direct linear map).
#[derive(Debug, Clone)]
pub struct HanoipMmio {
    base_address: u64,
    size_bytes: usize,
}

impl HanoipMmio {
    pub const fn new(base_address: u64, size_bytes: usize) -> Self {
        Self {
            base_address,
            size_bytes,
        }
    }

    pub fn base_address(&self) -> u64 {
        self.base_address
    }

    pub fn size_bytes(&self) -> usize {
        self.size_bytes
    }

    fn validate_offset(&self, offset: usize, width: usize) -> Result<usize, HalError> {
        let end = offset.checked_add(width).ok_or(HalError::InvalidOffset)?;
        if end > self.size_bytes {
            return Err(HalError::InvalidOffset);
        }
        if width > 1 && ((self.base_address as usize + offset) % width != 0) {
            return Err(HalError::InvalidOffset);
        }
        Ok(self.base_address as usize + offset)
    }
}

impl RegisterAccess for HanoipMmio {
    fn read_u8(&self, offset: usize) -> Result<u8, HalError> {
        let _phys = self.validate_offset(offset, 1)?;
        #[cfg(not(test))]
        unsafe {
            return Ok(core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + _phys) as *const u8));
        }
        #[cfg(test)]
        Ok(0)
    }

    fn write_u8(&mut self, offset: usize, val: u8) -> Result<(), HalError> {
        let _phys = self.validate_offset(offset, 1)?;
        #[cfg(not(test))]
        unsafe {
            core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + _phys) as *mut u8, val);
        }
        #[cfg(test)]
        let _ = val;
        Ok(())
    }

    fn read_u32(&self, offset: usize) -> Result<u32, HalError> {
        let _phys = self.validate_offset(offset, 4)?;
        #[cfg(not(test))]
        unsafe {
            return Ok(core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + _phys) as *const u32));
        }
        #[cfg(test)]
        Ok(0)
    }

    fn write_u32(&mut self, offset: usize, val: u32) -> Result<(), HalError> {
        let _phys = self.validate_offset(offset, 4)?;
        #[cfg(not(test))]
        unsafe {
            core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + _phys) as *mut u32, val);
        }
        #[cfg(test)]
        let _ = val;
        Ok(())
    }

    fn read_u64(&self, offset: usize) -> Result<u64, HalError> {
        let _phys = self.validate_offset(offset, 8)?;
        #[cfg(not(test))]
        unsafe {
            return Ok(core::ptr::read_volatile((crate::mm::PHYS_DIRECT_MAP + _phys) as *const u64));
        }
        #[cfg(test)]
        Ok(0)
    }

    fn write_u64(&mut self, offset: usize, val: u64) -> Result<(), HalError> {
        let _phys = self.validate_offset(offset, 8)?;
        #[cfg(not(test))]
        unsafe {
            core::ptr::write_volatile((crate::mm::PHYS_DIRECT_MAP + _phys) as *mut u64, val);
        }
        #[cfg(test)]
        let _ = val;
        Ok(())
    }

    fn barrier(&self) {
        #[cfg(not(test))]
        unsafe {
            core::arch::asm!("dsb sy", options(nostack));
        }
    }
}

/// Qualcomm PDC / GICv3 interrupt controller backed by `drivers::gicv3`.
#[derive(Debug, Clone)]
pub struct HanoipIrqController;

impl IrqController for HanoipIrqController {
    fn enable_irq(&mut self, irq_id: u32) -> Result<(), HalError> {
        #[cfg(not(test))]
        {
            let ok = crate::drivers::arm_verified_timer_and_unmask(irq_id);
            if !ok && irq_id >= 1020 {
                return Err(HalError::InvalidIrq);
            }
        }
        #[cfg(test)]
        let _ = irq_id;
        Ok(())
    }

    fn disable_irq(&mut self, irq_id: u32) -> Result<(), HalError> {
        #[cfg(not(test))]
        crate::drivers::disable_irq_lockfree(irq_id);
        #[cfg(test)]
        let _ = irq_id;
        Ok(())
    }

    fn ack_irq(&mut self) -> Result<u32, HalError> {
        #[cfg(not(test))]
        return Ok(crate::drivers::acknowledge_irq_ns());
        #[cfg(test)]
        Ok(1023)
    }

    fn eoi_irq(&mut self, irq_id: u32) -> Result<(), HalError> {
        #[cfg(not(test))]
        crate::drivers::end_of_interrupt_ns(irq_id);
        #[cfg(test)]
        let _ = irq_id;
        Ok(())
    }

    fn register_handler(&mut self, irq_id: u32, _handler_id: u32) -> Result<(), HalError> {
        if irq_id >= 1020 {
            return Err(HalError::InvalidIrq);
        }
        Ok(())
    }
}

/// Qualcomm coherent DMA memory descriptor.
#[derive(Debug, Clone)]
pub struct HanoipDmaAllocator;

impl DmaAllocator for HanoipDmaAllocator {
    fn allocate_coherent(&mut self, size_bytes: usize, alignment: usize) -> Result<(u64, usize), HalError> {
        res::alloc_coherent_dma(size_bytes, alignment)
    }

    fn free_coherent(&mut self, paddr: u64, size_bytes: usize) -> Result<(), HalError> {
        res::free_coherent_dma(paddr, size_bytes)
    }

    fn flush_cache(&self, paddr: u64, size_bytes: usize) -> Result<(), HalError> {
        res::clean_dcache_phys_range(paddr, size_bytes)
    }

    fn invalidate_cache(&self, paddr: u64, size_bytes: usize) -> Result<(), HalError> {
        res::flush_inv_dcache_phys_range(paddr, size_bytes)
    }
}

/// Qualcomm GCC (Global Clock Controller) interface backed by `hanoip_resources`.
#[derive(Debug, Clone)]
pub struct HanoipClockReset;

impl ClockResetController for HanoipClockReset {
    fn enable_clock(&mut self, clock_id: u32) -> Result<(), HalError> {
        res::enable_managed_clock(clock_id)
    }

    fn disable_clock(&mut self, clock_id: u32) -> Result<(), HalError> {
        res::disable_managed_clock(clock_id)
    }

    fn assert_reset(&mut self, reset_id: u32) -> Result<(), HalError> {
        res::reset_managed_block(reset_id, true)
    }

    fn deassert_reset(&mut self, reset_id: u32) -> Result<(), HalError> {
        res::reset_managed_block(reset_id, false)
    }

    fn get_frequency_hz(&self, clock_id: u32) -> Result<u64, HalError> {
        res::get_managed_clock_rate_hz(clock_id)
    }
}

/// Qualcomm GCC/DISP_CC GDSC power domain controller backed by `hanoip_resources`.
#[derive(Debug, Clone)]
pub struct HanoipPower;

impl PowerController for HanoipPower {
    fn set_domain_power(&mut self, domain_id: u32, state: PowerState) -> Result<(), HalError> {
        res::set_managed_power_domain(domain_id, state)
    }

    fn get_domain_power(&self, domain_id: u32) -> Result<PowerState, HalError> {
        res::get_managed_power_domain(domain_id)
    }
}

/// Qualcomm Hanoip device model descriptor.
#[derive(Debug, Clone)]
pub struct HanoipHalDevice {
    device_id: u32,
    name: &'static str,
    power_state: PowerState,
}

impl HanoipHalDevice {
    pub const fn new(device_id: u32, name: &'static str) -> Self {
        Self {
            device_id,
            name,
            power_state: PowerState::Active,
        }
    }
}

impl HalDevice for HanoipHalDevice {
    fn device_id(&self) -> u32 {
        self.device_id
    }

    fn name(&self) -> &str {
        self.name
    }

    fn power_state(&self) -> PowerState {
        self.power_state
    }

    fn set_power_state(&mut self, state: PowerState) -> Result<(), HalError> {
        self.power_state = state;
        Ok(())
    }

    fn capabilities(&self) -> u32 {
        0x01 // Qualcomm hardware capability
    }
}

/// Triggers an ARM PSCI v1.0 `SYSTEM_RESET` (`0x8400_0009`) warm restart via SM7150 EL3 `smc #0`,
/// with `MPM_PS_HOLD` (`0x0C26_4000 = 0`) fallback if EL3 PSCI returns.
pub fn psci_system_reset() -> ! {
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        core::arch::asm!(
            "dsb sy",
            "smc #0",
            in("x0") 0x8400_0009_u64,
            in("x1") 0_u64,
            in("x2") 0_u64,
            in("x3") 0_u64,
            options(nomem, nostack)
        );
    }
    #[cfg(not(test))]
    {
        for _ in 0..200_000 {
            core::hint::spin_loop();
        }
        res::deassert_ps_hold();
    }
    loop {
        #[cfg(all(not(test), target_arch = "aarch64"))]
        unsafe {
            core::arch::asm!("wfi", options(nomem, nostack));
        }
        #[cfg(any(test, not(target_arch = "aarch64")))]
        core::hint::spin_loop();
    }
}

/// Writes Qualcomm ABL `bootloader` restart magic into MSM IMEM (`0x146AA65C`)
/// and issues ARM PSCI `SYSTEM_RESET` (`0x8400_0009`) to enter `fastboot` cleanly.
pub fn psci_reboot_bootloader() -> ! {
    #[cfg(not(test))]
    {
        let _ = res::arm_imem_reboot_bootloader();
    }
    psci_system_reset()
}

/// Compile-time + runtime `hanoip_hw` bring-up capability flags.
/// Physical device drivers gate hardware MMIO paths behind this so host tests & QEMU never break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HanoipHwFlags {
    pub hw_enabled: bool,
    pub vsync_double_buf: bool,
    pub dfps_hw_switch: bool,
    pub touch_precision: bool,
    pub touch_debug_overlay: bool,
    pub realtime_statusbar: bool,
    pub pmic_fuel_gauge: bool,
    pub instant_backlight: bool,
    pub wcn3990_wifi_bt: bool,
    pub qmi_modem_poll: bool,
    pub adsp_audio: bool,
    pub camera_staged: bool,
    pub ramoops_pstore: bool,
}

impl HanoipHwFlags {
    pub const fn compile_default() -> Self {
        let on = cfg!(all(not(test), feature = "hanoip_hw"));
        Self {
            hw_enabled: on,
            vsync_double_buf: on,
            dfps_hw_switch: false,
            touch_precision: on,
            touch_debug_overlay: false,
            realtime_statusbar: true,
            pmic_fuel_gauge: on,
            instant_backlight: on,
            wcn3990_wifi_bt: on,
            qmi_modem_poll: on,
            adsp_audio: on,
            camera_staged: on,
            ramoops_pstore: on,
        }
    }
}

pub const fn hanoip_hw_enabled() -> bool {
    cfg!(all(not(test), feature = "hanoip_hw"))
}

pub const fn hanoip_hw_flags() -> HanoipHwFlags {
    HanoipHwFlags::compile_default()
}

/// Triggers an ARM PSCI v1.0 `SYSTEM_OFF` (`0x8400_0008`) clean shutdown via SM7150 EL3 `smc #0`,
/// with `MPM_PS_HOLD` (`0x0C26_4000 = 0`) fallback if EL3 PSCI returns.
pub fn psci_system_off() -> ! {
    #[cfg(not(test))]
    {
        res::clear_imem_restart_reason();
    }
    #[cfg(all(not(test), target_arch = "aarch64"))]
    unsafe {
        core::arch::asm!(
            "dsb sy",
            "smc #0",
            in("x0") 0x8400_0008_u64,
            in("x1") 0_u64,
            in("x2") 0_u64,
            in("x3") 0_u64,
            options(nomem, nostack)
        );
    }
    #[cfg(not(test))]
    {
        for _ in 0..200_000 {
            core::hint::spin_loop();
        }
        res::deassert_ps_hold();
    }
    loop {
        #[cfg(all(not(test), target_arch = "aarch64"))]
        unsafe {
            core::arch::asm!("wfi", options(nomem, nostack));
        }
        #[cfg(any(test, not(target_arch = "aarch64")))]
        core::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sp72_header_and_sp73_mmio_bounds() {
        let mut hdr = [0u8; 64];
        hdr[0x08..0x10].copy_from_slice(&0x80000u64.to_le_bytes());
        hdr[0x10..0x18].copy_from_slice(&0x200000u64.to_le_bytes());
        hdr[0x18..0x20].copy_from_slice(&0x0cu64.to_le_bytes());
        hdr[0x38..0x3C].copy_from_slice(b"ARM\x64");
        let parsed = inspect_arm64_header_bytes(&hdr);
        assert!(parsed.header_valid);
        assert!(parsed.magic_arm64_ok && parsed.granule_16k_flag_ok);

        hdr[0x38] = b'X';
        assert!(!inspect_arm64_header_bytes(&hdr).header_valid);

        let mmio = HanoipMmio::new(HANOIP_UART_ACTIVE_BASE, 0x4000);
        assert!(mmio.validate_offset(0x68, 4).is_ok());
        assert!(mmio.validate_offset(0x69, 4).is_err());
        assert!(mmio.validate_offset(0x4000, 4).is_err());

        let mut irq = HanoipIrqController;
        assert!(irq.register_handler(18, 1).is_ok());
        assert!(irq.register_handler(1023, 1).is_err());

        let mut dma = HanoipDmaAllocator;
        let (a1, sz1) = dma.allocate_coherent(512, 64).expect("dma1");
        let (a2, sz2) = dma.allocate_coherent(512, 64).expect("dma2");
        assert_ne!(a1, a2);
        assert!(dma.flush_cache(a1, sz1).is_ok());
        assert!(dma.invalidate_cache(a1, sz1).is_ok());
        assert!(dma.free_coherent(a1, sz1).is_ok());
        assert!(dma.free_coherent(a2, sz2).is_ok());

        let mut clk = HanoipClockReset;
        assert_eq!(clk.get_frequency_hz(res::ClockId::Wrap0Se3Uart as u32), Ok(19_200_000));
        assert!(clk.enable_clock(res::ClockId::Usb30PrimMaster as u32).is_ok());
        assert!(clk.disable_clock(res::ClockId::Usb30PrimMaster as u32).is_ok());
    }
}

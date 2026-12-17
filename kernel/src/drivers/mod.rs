//! Device drivers for IndK Microkernel

pub mod geni_uart;
pub mod gicv2;
pub mod gicv3;
pub mod pl011;
pub mod qcom_ipc;
pub mod rpmh;
pub mod spmi;
pub mod timer;
pub mod ufshci;
pub mod ufs_queue_lifecycle;
pub mod usb_dwc3;
pub mod virtio_blk;
pub mod wcn3990_bt;
pub mod bt_obex;
pub mod wcn3990_wifi;
pub mod wifi_net;

pub use gicv2::{GicV2, GIC, SPURIOUS_IRQ};
pub use gicv3::{
    activate_gicv3_ns_group1, acknowledge_irq_ns, active_timer_irq, arm_verified_timer_and_unmask,
    classify_icc_sre_access, disable_irq_lockfree, end_of_interrupt_ns, is_gicv3_dtb_mode,
    is_irq_dispatch_ready, probe_cpu_preflight, probe_timer_ppi_via_ispendr0, set_gicv3_dtb_mode,
    CpuGicPreflight, GicIdentVerdict, GICV3_REPORT,
};
pub use pl011::Pl011Uart;
pub use timer::{TIMER_IRQ, DEFAULT_TICK_HZ};

/// Summary of read-only QEMU virt VirtIO-MMIO transport scan (0x0A00_0000 .. 0x0A00_3E00).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtioMmioScanSummary {
    pub magic_slots: usize,
    pub active_devices: usize,
    pub blk_devices: usize,
    pub net_devices: usize,
    pub last_vendor_id: u32,
}

/// Scans QEMU virt's 32 VirtIO-MMIO transport slots (read-only) via `PHYS_DIRECT_MAP`.
/// Only intended after `PageTableManager16K::map_kernel_identity()` has mapped `0x0A00_0000`.
pub fn probe_qemu_virtio_mmio_slots() -> VirtioMmioScanSummary {
    const VIRTIO_MMIO_BASE: usize = 0x0A00_0000;
    const VIRTIO_MAGIC: u32 = 0x7472_6976; // "virt" little-endian
    let mut summary = VirtioMmioScanSummary {
        magic_slots: 0,
        active_devices: 0,
        blk_devices: 0,
        net_devices: 0,
        last_vendor_id: 0,
    };

    for slot in 0..32 {
        let base = crate::mm::PHYS_DIRECT_MAP + VIRTIO_MMIO_BASE + slot * 0x200;
        // SAFETY: `PageTableManager16K::map_kernel_identity()` maps 0x0A00_0000..0x0A00_4000 as DEVICE_MMIO.
        let (magic, dev_id, vendor_id) = unsafe {
            let magic = core::ptr::read_volatile(base as *const u32);
            let dev_id = core::ptr::read_volatile((base + 0x08) as *const u32);
            let vendor_id = core::ptr::read_volatile((base + 0x0C) as *const u32);
            (magic, dev_id, vendor_id)
        };
        if magic == VIRTIO_MAGIC {
            summary.magic_slots += 1;
            if dev_id != 0 {
                summary.active_devices += 1;
                summary.last_vendor_id = vendor_id;
                match dev_id {
                    1 => summary.net_devices += 1,
                    2 => summary.blk_devices += 1,
                    _ => {}
                }
            }
        }
    }
    summary
}

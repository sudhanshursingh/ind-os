//! Ind OS Device Manager Daemon (`devmgr`)
//!
//! Standards:
//! - REQ-USE-203: Device manager + hotplug events: capability handout
//! - INV-DEV-001: Zero ambient authority
//! - INV-DEV-002: Dynamic hotplug notification and capability revocation

#![no_std]

pub mod bus;
pub mod handout;
pub mod types;
pub mod virtio;

pub use bus::{HotplugEvent, HotplugEventBus, Subscriber};
pub use handout::{CapabilityHandoutRegistry, DeviceCapToken, DmaCapToken, IrqCapToken, MmioCapToken};
pub use types::{BusType, DeviceError, DeviceId, DeviceState, DeviceType, HardwareDescriptor};
pub use virtio::VirtioDeviceManager;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_dev_001_002_plug_bounds_and_unplug_revocation() {
        let mut dm = VirtioDeviceManager::new();
        let desc = HardwareDescriptor::new(0x0a00_0000, 512, 48, 0);
        let tok = dm.plug_device(0, DeviceType::Block, desc).unwrap();
        assert!(tok.mmio.check_access(0, 512).is_ok());
        assert_eq!(tok.mmio.check_access(0, 513), Err(DeviceError::AccessDenied));
        assert!(tok.irq.check_handle(48).is_ok());
        assert_eq!(tok.irq.check_handle(49), Err(DeviceError::AccessDenied));

        let dev_id = dm.unplug_device(0).unwrap();
        assert_eq!(dev_id.bus_index, 0);
        assert_eq!(dm.plug_device(8, DeviceType::Network, desc), Err(DeviceError::DeviceNotFound));
    }
}

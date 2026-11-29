//! Platform Backends for Ind OS Hardware Abstraction Layer (HAL)
//!
//! Real hardware backends for QEMU virt and Motorola Moto G60 (Qualcomm Snapdragon 732G).

pub mod qemu_virt;
pub mod hanoip;
pub mod display_panel;
pub mod hanoip_display;
pub mod geni_spi;
pub mod ilitek_tddi;
pub mod qcom_watchdog;
pub mod touch_controller_core;
pub mod ufs_hanoip;
pub mod hanoip_subsystems;
pub mod hanoip_probes;
pub mod hanoip_wireless;

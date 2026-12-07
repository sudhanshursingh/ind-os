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
pub mod hanoip_pmic;
pub mod geni_i2c;
pub mod audio_hanoip;
pub mod battery_hanoip;
pub mod camera_hanoip;
pub mod sdhci_hanoip;
pub mod hanoip_subsystems_hw;
pub mod hanoip_probes;
pub mod hanoip_resources;
pub mod hanoip_wireless;
pub mod ramoops;

//! Shared Kernel System Services (`A1`, `A2`, `A3`, `B1`, `B2` & Platform Abstractions)
//!
//! Architectural boundary (`Part 3`):
//! - Hardware access stays inside `crate::drivers` and `crate::hal`.
//! - Applications and `kernel/src/ui/` consume shared telemetry snapshots and trigger
//!   service actions through well-defined system-service APIs without duplicating
//!   audio stacks, PMIC polling, alarm persistence, screenshot encoding, or modem IPC.

#![forbid(unsafe_code)]

pub mod alarm;
pub mod audio;
pub mod battery;
pub mod bt_transfer;
pub mod camera;
pub mod location;
pub mod messaging;
pub mod music;
pub mod net;
pub mod pkgmgr;
pub mod screenshot;
pub mod telephony;

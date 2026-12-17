//! Userspace Execution Runtime Module for IndK (`DEBT-05`)
//!
//! Launches genuine standalone ARM64 EL0 `INDBIN` payloads (`SP-42` lifecycle workers,
//! `indus-testsuite` Stage 152, and multi-daemon IPC Stage 155 `initd` + `devmgr` + `logd` + `uxd`).
//! Obsolete Phase 5 EL1 mirror modules were retired under `DEBT-05`.

pub mod runtime;

pub use runtime::{launch_autonomous_runtime, run_m5_coexist_el0_cycle, M5CoexistStats};

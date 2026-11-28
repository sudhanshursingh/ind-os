//! Ind OS Whole-System Integration Test Runner
//!
//! Constitutional References:
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

#![no_std]
#![no_main]

use core::panic::PanicInfo;
use indus_testsuite::{JourneyStatus, SoakHarness, UserJourneyRunner};

/// Executes all 5 scripted userspace journeys and the 100-cycle zero-leak soak.
/// Invoked in EL0 by `el0_crt0.s` (`indus_el0_start`), which forwards exit code to `SYS_EXIT`.
#[no_mangle]
pub extern "C" fn indus_el0_testsuite_run() -> i64 {
    let reports = UserJourneyRunner::run_all();
    let mut i = 0;
    while i < reports.len() {
        if reports[i].status != JourneyStatus::Passed {
            return (i as i64) + 1;
        }
        i += 1;
    }
    let soak = SoakHarness::run_cycles(100);
    if !soak.passed || soak.completed_cycles != 100 || soak.leak_count != 0 {
        return 10;
    }
    0
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    let _rc = indus_el0_testsuite_run();
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

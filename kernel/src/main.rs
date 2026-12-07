//! Ind OS Microkernel (IndK) Main Entry Point
//! Architecture: Dual-Granule ARM64 (16KB Kernel TG1 + 4KB Userspace TG0)
//! Reference: Development Bible §8.7, §8.9, §14, §16.1

#![no_std]
#![no_main]

extern crate alloc;

pub mod arch;
pub mod audit;
pub mod capability;
pub mod console;
pub mod consent;
pub mod drivers;
pub mod driver_framework;
pub mod ds;
pub mod formal_models;
pub mod interrupts;
pub mod ipc;
pub mod loader;
pub mod logger;
pub mod fs;
pub mod hal;
pub mod mm;
pub mod object;
pub mod panic;
pub mod policy;
pub mod redteam;
pub mod smp;
pub mod sync;
pub mod syscall;
pub mod task;
pub mod services;
pub mod telemetry;
pub mod time;
#[forbid(unsafe_code)]
pub mod ui;
pub mod userspace;
pub mod verification;
pub mod vfs;

const GIT_HASH: &str = env!("INDK_GIT_HASH");
const TARGET_ARCH: &str = env!("INDK_TARGET_ARCH");
const PLATFORM: &str = env!("INDK_PLATFORM");

/// Early platform-specific hardware initialization.
/// On Moto G60 (hanoip), suppresses QEMU PL011 and GIC MMIO access.
/// On QEMU virt, initializes the PL011 UART early serial console.
fn platform_early_init() {
    if PLATFORM == "hanoip" {
        console::set_console_base(0); // Safely disable QEMU PL011 MMIO access
        drivers::gicv2::GIC.lock().set_bases(0, 0); // Safely disable QEMU GIC MMIO access
        // Immediately disarm and kick Qualcomm APCS hardware watchdog (0x17C1_0000)
        unsafe {
            hal::platform::qcom_watchdog::early_disable_physical();
        }
        // Immediate hardware boot heartbeat: replace bootloader logo with Ind OS visual state
        unsafe {
            hal::platform::hanoip_display::paint_indos_hardware_splash();
        }
    } else {
        console::init_console();
    }
}

/// Emits the authoritative IndK boot banner with architecture and provenance metadata.
fn print_boot_banner() {
    println!();
    println!("==================================================");
    println!(" [BOOT] IndK ARM64 Microkernel Starting...");
    println!("  Build Commit:   {}", GIT_HASH);
    println!("  Architecture:   {}", TARGET_ARCH);
    println!("  Platform:       {}", PLATFORM);
    println!("==================================================");
    println!(" [BOOT] Vector table (VBAR_EL1) online.");
    println!(" [BOOT] Early kernel stack verified (INV-BOOT-002).");
}

/// Kernel main entry point called from `boot.s` after EL1 transition & stack setup.
/// Executes the unified kernel bring-up lifecycle for both Moto G60 and QEMU virt.
#[no_mangle]
pub extern "C" fn kernel_main(dtb_addr: usize) -> ! {
    // 1. Early platform setup (console & MMIO gating)
    platform_early_init();

    // 2. Authoritative boot banner
    print_boot_banner();

    // 3. Early boot stage markers
    stage_marker!("01_RESET", "ARM64 EL1 entry and early stack established");
    stage_marker!("02_VECTORS", "VBAR_EL1 exception vectors armed (INV-BOOT-004)");
    stage_marker!("03_CONSOLE", "PL011 early serial console driver online");

    // Logging system status
    log_info!("boot", "IndK microkernel core initialization sequence starting");
    log_debug!("arch", "Execution state: EL1h, interrupts masked, MMU identity");

    // 4. Early bootstrap, DTB discovery & dual-granule MMU activation (Stages 04 through 16B)
    // Pass bootloader DTB pointer cleanly into early bootstrap on all platforms.
    // Unpopulated placeholder memory nodes or malformed DTBs fall back safely without panic.
    let (kernel_root, _cpu_features) = verification::run_early_bootstrap(dtb_addr);

    // 5. Higher-half translation regime handover (TTBR1_EL1 direct map)
    transition_to_higher_half(kernel_root);
}

/// Performs architectural transition to the higher-half direct map (TTBR1_EL1 regime).
/// Updates drivers, heap, stack pointer, and vector base table.
fn transition_to_higher_half(kernel_root: usize) -> ! {
    // Update Console & GIC drivers to Higher-Half Direct Map (TTBR1_EL1)
    if PLATFORM != "hanoip" {
        console::set_console_base(mm::PHYS_DIRECT_MAP + drivers::pl011::DEFAULT_PL011_BASE);
        drivers::gicv2::GIC.lock().set_bases(
            mm::PHYS_DIRECT_MAP + drivers::gicv2::GICD_BASE,
            mm::PHYS_DIRECT_MAP + drivers::gicv2::GICC_BASE,
        );
    }

    // SAFETY: Heap structures remain contiguous and are shifted to the higher-half direct map.
    unsafe {
        mm::HEAP.shift_to_higher_half();
    }

    // Update Stack Pointer (SP) and Vector Base (VBAR_EL1) to Higher-Half Direct Map
    // SAFETY: SP and VBAR_EL1 are updated to higher-half addresses before jumping.
    unsafe {
        core::arch::asm!(
            "movz x1, #0x8000, lsl #32",
            "movk x1, #0xffff, lsl #48",
            "mov x0, sp",
            "orr x0, x0, x1",
            "mov sp, x0",
            "mrs x0, vbar_el1",
            "orr x0, x0, x1",
            "msr vbar_el1, x0",
            "isb",
            out("x0") _,
            out("x1") _,
            options(nostack)
        );
    }

    let higher_half_entry = mm::PHYS_DIRECT_MAP + (kernel_main_higher_half as *const () as usize);
    // SAFETY: Transmuting valid higher-half function pointer.
    let higher_half_fn: extern "C" fn(usize) -> ! = unsafe {
        core::mem::transmute(higher_half_entry)
    };
    higher_half_fn(kernel_root);
}

/// Higher-Half Kernel Execution Entry Point (running strictly in TTBR1_EL1 with 16KB Granule).
/// Dispatches Phase 2-5 verification and enters the runtime event loop.
///
/// Dispatches Gate G2 and Phase 2 stress & lock discipline verification:
/// - "31_STRESS_SOAK_TESTS"
/// - "32_LOCK_DISCIPLINE_AUDIT"
/// - "33_GATE_G2_READY"
#[inline(never)]
pub extern "C" fn kernel_main_higher_half(kernel_root: usize) -> ! {
    let _ = time::init_wall_clock();
    // Re-verify watchdog disarm in higher-half direct map
    if PLATFORM == "hanoip" {
        let plan = mm::HARDWARE_INVENTORY.lock().memory_plan;
        let active_fb = hal::platform::display_panel::detect_active_scanout_fb();
        let rsnap = hal::platform::ramoops::init_hanoip(plan.fb_start, plan.fb_end, active_fb);
        logger::register_ramoops_sink(hal::platform::ramoops::record_line);
        hal::platform::ramoops::record_line(
            "BOOT",
            if rsnap.prev_panic {
                "warm reboot after panic (last_kmsg preserved)"
            } else {
                "hanoip higher-half boot"
            },
        );
        hal::platform::qcom_watchdog::disable();
        // SP-71B: Strictly read-only GICv3 CPU preflight and GICD/GICR hardware identification.
        drivers::gicv3::run_readonly_identification();
        // SP-71C: Activate Non-secure Group 1 GICv3 distributor, GICR_WAKER, and ICC_*_EL1 (DAIF.I still masked).
        if drivers::activate_gicv3_ns_group1().is_ok() {
            // Derive NS EL1 physical timer PPI hint from /soc/timer tuple 1 when available.
            let dt_ns_phys_ppi = {
                let inv = mm::HARDWARE_INVENTORY.lock();
                if inv.dtb.timer.found && inv.dtb.timer.raw_interrupt_word_count >= 6 {
                    let t_type = inv.dtb.timer.raw_interrupt_words[3];
                    let t_num = inv.dtb.timer.raw_interrupt_words[4];
                    if t_type == 1 && t_num < 16 {
                        Some(16 + t_num)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            // SP-71D: Empirically identify wired timer PPI bit in GICR_ISPENDR0 via before/after delta, then unmask & verify ticks.
            if let Some(timer_ppi) = drivers::probe_timer_ppi_via_ispendr0(dt_ns_phys_ppi) {
                let _ = drivers::arm_verified_timer_and_unmask(timer_ppi);
            }
        }
        // Enter SP-76/77/78/79 physical multi-screen compositor & input loop while petting APCS watchdog.
        hal::platform::hanoip_display::run_interactive_display_loop();
    }

    // Execute all post-MMU verification and subsystem bring-up stages (Stages 16C through 151)
    verification::run_verification_stages(kernel_root);

    println!();
    println!("==================================================");
    println!(" [BOOT] IndK ARM64 Microkernel Initialization Complete.");
    println!("  Core Subsystems: MMU, Heap, GICv2, Sched, IPC, Caps, IndFS [ONLINE]");
    println!("  Architecture:    {} | Platform: {}", TARGET_ARCH, PLATFORM);
    println!("  System State:    Kernel initialization complete. Entering runtime.");
    println!("==================================================");

    // Enter target-appropriate runtime loop
    enter_runtime();
}

/// Dispatches runtime execution:
/// - On Moto G60 (hanoip): executes physical display & touch event loop on top of the initialized kernel.
/// - On QEMU virt / headless: enters architecture-appropriate low-power wait-for-event idle loop.
fn enter_runtime() -> ! {
    if PLATFORM == "hanoip" {
        hal::platform::hanoip_display::run_interactive_display_loop();
    } else {
        // Launch autonomous native userspace runtime (PID 1 / PID 2 EL0 execution)
        userspace::launch_autonomous_runtime();
        loop {
            // SAFETY: Architecture-appropriate low-power wait-for-event.
            unsafe {
                core::arch::asm!("wfe", options(nomem, nostack));
            }
        }
    }
}

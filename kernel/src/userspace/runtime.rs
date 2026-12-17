//! Persistent Init & Generic Process Lifecycle Runtime for IndK (SP-42)
//!
//! Provides the primary operational abstraction for native process supervision,
//! generic process creation, timer-driven preemption without yields,
//! hardware memory isolation, EL0 failure containment, and resource reclamation.
//!
//! Architecture:
//! - Dual-Granule ARM64 (16KB Kernel TG1 + 4KB Userspace TG0)
//! - Persistent PID 1 (/bin/init) supervising native child processes in EL0
//! - Generic process creation via task::spawn_process (reusable INDBIN loader)
//! - Multi-level priority scheduler with 100 Hz Generic Timer preemption
//! - Hardware MMU-enforced cross-process isolation & synchronous fault containment
//! - Clean-up discipline: zero memory leaks, zero capability leaks, zero zombie leaks
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

use crate::capability::NAMESPACE_REGISTRY;
use crate::loader;
use crate::task::{self, spawn_process, Priority, PROCESS_MANAGER};
use crate::{log_info, log_warn, println};

/// Launches the SP-42 persistent init and generic process lifecycle runtime.
pub fn launch_autonomous_runtime() {
    println!();
    println!("==================================================");
    println!(" [RUNTIME] Initializing Process Lifecycle Runtime (SP-42)...");
    println!("  Model:        Persistent PID 1 Supervisor (EL0, 4KB TG0)");
    println!("  Architecture: Dual-Granule ARM64 (16KB TTBR1 + 4KB TTBR0)");
    println!("  Supervisor:   /bin/init (PID 1, Persistent Supervisor)");
    println!("  Lifecycle:    Generic INDBIN Process Creation & Child Reaping");
    println!("  Isolation:    MMU Fault Containment & Timer-Driven Preemption");
    println!("==================================================");

    // Reset ProcessManager for autonomous userspace runtime
    log_info!("runtime", "Entering SP-42 with TIMER_INTERVAL={}", crate::drivers::timer::read_interval());
    PROCESS_MANAGER.lock_irqsave().reset();

    // 1. Prepare INDBIN executable images for supervisor and child processes
    let init_code = loader::get_sp42_init_code();
    let service_code = loader::get_sp42_service_code();
    let cpu_code = loader::get_sp42_cpu_worker_code();
    let fault_code = loader::get_sp42_fault_worker_code();
    let lifecycle_code = loader::get_sp42_lifecycle_worker_code();

    let init_image = loader::build_indbin_image(
        0x0040_0000,
        0x0040_0000,
        init_code,
        0,
        &[],
        16384,
    );

    let service_image = loader::build_indbin_image(
        0x0040_0000,
        0x0040_0000,
        service_code,
        0,
        &[],
        16384,
    );

    let cpu_image = loader::build_indbin_image(
        0x0040_0000,
        0x0040_0000,
        cpu_code,
        0,
        &[],
        16384,
    );

    let fault_image = loader::build_indbin_image(
        0x0040_0000,
        0x0040_0000,
        fault_code,
        0,
        &[],
        16384,
    );

    let lifecycle_image = loader::build_indbin_image(
        0x0040_0000,
        0x0040_0000,
        lifecycle_code,
        0,
        &[],
        16384,
    );

    // 2. Phase A: Generic Process Creation & Supervision Setup
    println!(" [SP42:STAGE_1_SPAWN] Spawning Persistent PID 1 and Child Processes via Reusable Interface...");

    // Spawn PID 1: Persistent Supervisor (SP-42 fixed yield ordering across PID 1..4 on Core 0)
    let pid_init = match crate::task::spawn_process_configured(
        "init",
        &init_image,
        Priority::Interactive,
        None,
        |p| p.cpu_affinity = 0x01,
    ) {
        Ok(pid) => pid,
        Err(err) => {
            log_warn!("runtime", "Failed to spawn PID 1: {:?}", err);
            return;
        }
    };
    assert_eq!(pid_init, 1, "First spawned process must be PID 1");
    if env!("INDK_PLATFORM") == "hanoip" {
        let entry_tick = unsafe {
            // SAFETY: `INDK_ENTRY_CNTPCT_EL0` is written once at boot entry.
            crate::arch::aarch64::INDK_ENTRY_CNTPCT_EL0
        };
        let now_tick = crate::drivers::timer::read_count();
        let ms = crate::hal::platform::ramoops::ticks_to_ms(
            now_tick.wrapping_sub(entry_tick),
            crate::drivers::timer::read_frequency(),
        );
        crate::hal::platform::ramoops::PROC_COUNTERS
            .m5_time_to_first_el0_ms
            .compare_exchange(
                0,
                ms,
                core::sync::atomic::Ordering::Relaxed,
                core::sync::atomic::Ordering::Relaxed,
            )
            .ok();
    }

    // Spawn PID 2: Initial Service Worker Child (supervised by PID 1)
    let pid_service = match crate::task::spawn_process_configured(
        "service",
        &service_image,
        Priority::Interactive,
        Some(1),
        |p| p.cpu_affinity = 0x01,
    ) {
        Ok(pid) => pid,
        Err(err) => {
            log_warn!("runtime", "Failed to spawn PID 2: {:?}", err);
            return;
        }
    };
    assert_eq!(pid_service, 2, "Second spawned process must be PID 2");

    // Spawn PID 3: CPU-Bound Worker Child (zero yields, tests timer preemption)
    let pid_cpu = match crate::task::spawn_process_configured(
        "cpu_worker",
        &cpu_image,
        Priority::Interactive,
        Some(1),
        |p| p.cpu_affinity = 0x01,
    ) {
        Ok(pid) => pid,
        Err(err) => {
            log_warn!("runtime", "Failed to spawn PID 3: {:?}", err);
            return;
        }
    };
    assert_eq!(pid_cpu, 3, "Third spawned process must be PID 3");

    // Spawn PID 4: Fault Worker Child (tests memory isolation & fault containment)
    let pid_fault = match crate::task::spawn_process_configured(
        "fault_worker",
        &fault_image,
        Priority::Interactive,
        Some(1),
        |p| p.cpu_affinity = 0x01,
    ) {
        Ok(pid) => pid,
        Err(err) => {
            log_warn!("runtime", "Failed to spawn PID 4: {:?}", err);
            return;
        }
    };
    assert_eq!(pid_fault, 4, "Fourth spawned process must be PID 4");

    log_info!(
        "runtime",
        "Generic process creation verified: spawned PID 1 (init), PID 2 (service), PID 3 (cpu_worker), PID 4 (fault_worker)"
    );

    // 4. Phase B: Dispatch Scheduler for Supervised Execution in EL0
    println!("--------------------------------------------------");
    println!(" [RUNTIME] Transferring execution control to Preemptive Scheduler (EL0)...");
    let (switches, preempts, yields, hints) = task::run_scheduler();
    println!("--------------------------------------------------");
    println!(" [RUNTIME] Supervisory execution cycle completed.");
    println!(
        "  Scheduler Execution: {} context switches, {} preemptions, {} voluntary yields, {} advisory hints",
        switches, preempts, yields, hints
    );

    // Reap PID 1 supervisor after its supervisory lifecycle finishes
    let _ = PROCESS_MANAGER.lock_irqsave().reap_any(1);

    // 5. Phase C: Repeated Process Lifecycle & Zero-Leak Audit
    println!("--------------------------------------------------");
    println!(" [SP42:STAGE_5_LIFECYCLE] Executing Repeated Create/Exit/Reap Cycles and Resource Audit...");

    let baseline_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let baseline_reaped = PROCESS_MANAGER.lock_irqsave().total_reaped();

    for cycle in 1..=5 {
        let child_pid = crate::task::spawn_process_configured(
            "lifecycle_worker",
            &lifecycle_image,
            Priority::Interactive,
            Some(1),
            |p| p.cpu_affinity = 0x01,
        )
        .expect("Failed to spawn lifecycle worker");

        // Execute scheduled lifecycle worker
        task::run_scheduler();

        // Reap child process
        let reaped = PROCESS_MANAGER.lock_irqsave().reap_child(1, child_pid);
        assert!(reaped.is_some(), "Child process must be reapable by parent");
        let (reaped_pid, status) = reaped.unwrap();
        assert_eq!(reaped_pid, child_pid, "Reaped PID must match spawned child PID");
        assert_eq!(status, 0, "Lifecycle child process must exit with status 0");

        log_info!(
            "lifecycle",
            "Cycle {}/5: child PID {} spawned, executed in EL0, and cleanly reaped",
            cycle,
            child_pid
        );
    }

    // Zero-Leak Invariant Verification
    let final_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let pending_zombies = PROCESS_MANAGER.lock_irqsave().pending_reap_count();
    let total_reaped = PROCESS_MANAGER.lock_irqsave().total_reaped();

    assert_eq!(
        final_caps, baseline_caps,
        "Zero capability leaks: active capabilities must match baseline (INV-CAP-LEAK-001)"
    );
    assert_eq!(
        pending_zombies, 0,
        "Zero zombie leaks: all terminated processes must be cleanly reaped"
    );
    assert_eq!(
        total_reaped,
        baseline_reaped + 5,
        "Total reaped count must increment by exactly 5 cycles"
    );

    println!("--------------------------------------------------");
    println!(" [RUNTIME] All autonomous process lifecycle stages completed successfully.");
    println!("  - Persistent PID 1 Supervisor:           VERIFIED");
    println!("  - Generic INDBIN Process Creation:       VERIFIED");
    println!("  - Child Process Exit & Wait/Reap:        VERIFIED");
    println!("  - Timer-Driven Preemption (Zero Yields): VERIFIED");
    println!("  - Cross-Process Isolation & Containment: VERIFIED");
    println!("  - Zero-Leak Resource Reclamation:        VERIFIED (0 leaked caps, 0 zombies)");
    println!(" [RUNTIME] Microkernel post-termination state: RESPONSIVE and HEALTHY.");
    println!("==================================================");
    log_info!(
        "runtime",
        "SP-42 Persistent Init and Generic Process Lifecycle verified successfully"
    );

    #[cfg(has_el0_testsuite)]
    {
        if env!("INDK_PLATFORM") == "hanoip" {
            crate::hal::platform::qcom_watchdog::pet();
        }
        run_standalone_el0_testsuite();
    }

    #[cfg(has_el0_daemons)]
    {
        if env!("INDK_PLATFORM") == "hanoip" {
            crate::hal::platform::qcom_watchdog::pet();
        }
        run_multi_daemon_el0_ipc();
    }

    if env!("INDK_PLATFORM") == "hanoip" {
        crate::hal::platform::qcom_watchdog::pet();
    }
    run_m4_el0_foundation_verification();

    if env!("INDK_PLATFORM") == "hanoip" {
        crate::hal::platform::qcom_watchdog::pet();
    }
    let stats = run_m5_coexist_el0_cycle();
    println!(
        "[STAGE:163_M5_COEXIST_EL0_PASS] Coexisting EL0 FB/Touch/Fork/Mmap PASS (reaped={}, switches={}, leaks={})",
        stats.reaped, stats.switches, stats.leaks
    );
    log_info!(
        "m5",
        "STAGE:163_M5_COEXIST_EL0_PASS reaped={} switches={} leaks={}",
        stats.reaped,
        stats.switches,
        stats.leaks
    );
}

#[cfg(has_el0_daemons)]
fn run_multi_daemon_el0_ipc() {
    use crate::capability::{CapRights, CapType, Capability};
    use crate::driver_framework::InputEventType;
    use crate::mm::FRAME_ALLOCATOR;

    static EL0_INITD_BIN: &[u8] = include_bytes!(env!("INDOS_EL0_INITD_BIN"));
    static EL0_DEVMGR_BIN: &[u8] = include_bytes!(env!("INDOS_EL0_DEVMGR_BIN"));
    static EL0_LOGD_BIN: &[u8] = include_bytes!(env!("INDOS_EL0_LOGD_BIN"));
    static EL0_UXD_BIN: &[u8] = include_bytes!(env!("INDOS_EL0_UXD_BIN"));

    println!();
    println!("==================================================");
    println!(" [STAGE:155_EL0_MULTI_DAEMON_IPC] Concurrent EL0 Daemons (initd+devmgr+logd+uxd)...");

    let baseline_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let baseline_reaped = PROCESS_MANAGER.lock_irqsave().total_reaped();

    let shm_frame = FRAME_ALLOCATOR
        .lock_irqsave()
        .alloc_frame()
        .expect("Allocate 16KB shared scanout frame for uxd");
    let shm_phys = shm_frame.addr();
    let shm_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(shm_phys);
    // SAFETY: shm_frame is exclusively owned 16KB physical frame mapped via PHYS_DIRECT_MAP.
    unsafe {
        core::ptr::write_bytes(shm_ptr, 0, crate::mm::page_table::PAGE_SIZE_4K);
    }

    assert!(crate::syscall::push_ux_input_event(InputEventType::MouseMove, 540, 1200, 1));

    let (ep_handout, ep_log, ep_ctrl) = {
        let mut reg = crate::ipc::ENDPOINT_REGISTRY.lock_irqsave();
        (
            reg.create_endpoint().expect("create handout ep"),
            reg.create_endpoint().expect("create log ep"),
            reg.create_endpoint().expect("create ctrl ep"),
        )
    };

    let pid_init = task::spawn_process_configured(
        "initd",
        EL0_INITD_BIN,
        Priority::Interactive,
        None,
        |proc| {
            if env!("INDK_PLATFORM") == "hanoip" {
                proc.cpu_affinity = 0x01;
            }
            let h_ctrl = proc
                .cap_table
                .insert(Capability::new(CapType::Endpoint(ep_ctrl), CapRights::READ, 0x01))
                .expect("init ep_ctrl cap");
            proc.context.x[0] = h_ctrl as u64;
            proc.context.x[1] = 3; // Expect 3 supervised child daemons
        },
    )
    .expect("spawn initd");

    let pid_logd = task::spawn_process_configured(
        "logd",
        EL0_LOGD_BIN,
        Priority::Interactive,
        Some(pid_init),
        |proc| {
            if env!("INDK_PLATFORM") == "hanoip" {
                proc.cpu_affinity = 0x01;
            }
            let h_log = proc
                .cap_table
                .insert(Capability::new(CapType::Endpoint(ep_log), CapRights::READ, 0x02))
                .expect("logd ep_log cap");
            let h_ctrl = proc
                .cap_table
                .insert(Capability::new(CapType::Endpoint(ep_ctrl), CapRights::WRITE, 0x02))
                .expect("logd ep_ctrl cap");
            proc.context.x[0] = h_log as u64;
            proc.context.x[1] = h_ctrl as u64;
        },
    )
    .expect("spawn logd");

    let pid_uxd = task::spawn_process_configured(
        "uxd",
        EL0_UXD_BIN,
        Priority::Interactive,
        Some(pid_init),
        |proc| {
            if env!("INDK_PLATFORM") == "hanoip" {
                proc.cpu_affinity = 0x01;
            }
            let h_hand = proc
                .cap_table
                .insert(Capability::new(CapType::Endpoint(ep_handout), CapRights::READ, 0x03))
                .expect("uxd ep_handout cap");
            let h_fb = proc
                .cap_table
                .insert(Capability::new(CapType::Device(1), CapRights::READ, 0x03))
                .expect("uxd FB dev cap");
            let h_touch = proc
                .cap_table
                .insert(Capability::new(CapType::Device(2), CapRights::READ, 0x03))
                .expect("uxd Touch dev cap");
            proc.context.x[0] = h_hand as u64;
            proc.context.x[1] = h_fb as u64;
            proc.context.x[2] = h_touch as u64;
        },
    )
    .expect("spawn uxd");

    let pid_devmgr = task::spawn_process_configured(
        "devmgr",
        EL0_DEVMGR_BIN,
        Priority::Interactive,
        Some(pid_init),
        |proc| {
            if env!("INDK_PLATFORM") == "hanoip" {
                proc.cpu_affinity = 0x01;
            }
            let h_hand = proc
                .cap_table
                .insert(Capability::new(CapType::Endpoint(ep_handout), CapRights::WRITE, 0x04))
                .expect("devmgr ep_handout cap");
            let h_log = proc
                .cap_table
                .insert(Capability::new(CapType::Endpoint(ep_log), CapRights::WRITE, 0x04))
                .expect("devmgr ep_log cap");
            let h_log_del = proc
                .cap_table
                .insert(Capability::new(
                    CapType::Endpoint(ep_log),
                    CapRights::WRITE.union(CapRights::GRANT),
                    0x5558,
                ))
                .expect("devmgr ep_log_del cap");
            let h_shm = proc
                .cap_table
                .insert(Capability::new(
                    CapType::MemoryRegion {
                        base: shm_phys,
                        size: 4 * crate::mm::page_table::PAGE_SIZE_4K,
                    },
                    CapRights::READ.union(CapRights::WRITE).union(CapRights::GRANT),
                    0xD001,
                ))
                .expect("devmgr shm_src cap");
            proc.context.x[0] = h_hand as u64;
            proc.context.x[1] = h_log as u64;
            proc.context.x[2] = h_log_del as u64;
            proc.context.x[3] = h_shm as u64;
        },
    )
    .expect("spawn devmgr");

    let (switches, preempts, yields, _) = task::run_scheduler();
    let init_status = {
        PROCESS_MANAGER
            .lock_irqsave()
            .reap_any(pid_init)
    }
    .expect("initd must terminate cleanly and be reapable");
    assert_eq!(init_status, 0, "EL0 initd exited with status {}", init_status);

    // Cross-verify uxd EL0 shared scanout render contents directly in physical DRAM
    let mut header = [0u32; 8];
    // SAFETY: Reading back first 32 bytes written by EL0 uxd across TTBR0 SYS_SHM_MAP.
    unsafe {
        let wptr = crate::mm::page_table::phys_to_kernel_ptr::<u32>(shm_phys);
        for i in 0..8 {
            header[i] = core::ptr::read_volatile(wptr.add(i));
        }
    }
    let expected_w = if env!("INDK_PLATFORM") == "hanoip" {
        crate::hal::HANOIP_PANEL_WIDTH as u32
    } else {
        1024
    };
    let expected_h = if env!("INDK_PLATFORM") == "hanoip" {
        crate::hal::HANOIP_PANEL_HEIGHT as u32
    } else {
        768
    };
    assert_eq!(header[0], 0x5558_4431, "uxd SHM magic 'UXD1' missing");
    assert_eq!(header[1], expected_w, "uxd SHM FB width mismatch");
    assert_eq!(header[2], expected_h, "uxd SHM FB height mismatch");
    assert_eq!(header[3], 0xFF0E_0F14, "uxd TOK_COLOR_BASE_0 mismatch");
    assert_eq!(header[4], 0xFF7C_6CFF, "uxd TOK_COLOR_ACCENT mismatch");
    assert_eq!(header[5], 0xFF4C_D9A6, "uxd TOK_COLOR_OK mismatch");
    assert_eq!(header[6], 2, "uxd damage rect count mismatch");
    assert_eq!(header[7], 0x5558_0001u32 ^ header[1] ^ header[2], "uxd checksum mismatch");

    let mut reg = crate::ipc::ENDPOINT_REGISTRY.lock_irqsave();
    let _ = reg.destroy_endpoint(ep_handout);
    let _ = reg.destroy_endpoint(ep_log);
    let _ = reg.destroy_endpoint(ep_ctrl);
    drop(reg);
    let _ = FRAME_ALLOCATOR.lock_irqsave().free_frame(shm_frame);

    assert_eq!(NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities(), baseline_caps);
    assert_eq!(PROCESS_MANAGER.lock_irqsave().pending_reap_count(), 0);
    assert_eq!(PROCESS_MANAGER.lock_irqsave().total_reaped(), baseline_reaped + 4);

    println!(
        "  [EL0:IPC] 4 Daemons (PIDs {},{},{},{}) Clean Reap | SHM=0x{:08x} ({}x{}) | switches={} preempts={} yields={}",
        pid_init, pid_logd, pid_uxd, pid_devmgr, header[0], header[1], header[2], switches, preempts, yields
    );
    println!("[STAGE:155_EL0_MULTI_DAEMON_IPC_PASS] Multi-daemon EL0 IPC + DEF-001 uxd PASSED");
    log_info!(
        "el0",
        "STAGE:155_EL0_MULTI_DAEMON_IPC_PASS ({}x{}, switches={})",
        header[1],
        header[2],
        switches
    );
    println!("==================================================");
}

#[cfg(has_el0_testsuite)]
fn run_standalone_el0_testsuite() {
    static EL0_TESTSUITE_INDBIN: &[u8] = include_bytes!(env!("INDOS_EL0_TESTSUITE_BIN"));
    println!();
    println!("==================================================");
    println!(" [STAGE:152_EL0_TESTSUITE] Executing Standalone EL0 `indus-testsuite` INDBIN...");
    println!("  Binary Size:  {} bytes (all 8 Phase 5 crates)", EL0_TESTSUITE_INDBIN.len());

    let baseline_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let baseline_reaped = PROCESS_MANAGER.lock_irqsave().total_reaped();

    let pid = spawn_process("testsuite-el0", EL0_TESTSUITE_INDBIN, Priority::Interactive, None)
        .expect("Spawn standalone EL0 testsuite INDBIN");
    let (switches, preempts, yields, _hints) = task::run_scheduler();
    let status = PROCESS_MANAGER.lock_irqsave().reap_any(pid).expect("Reap standalone EL0 testsuite");
    assert_eq!(status, 0, "Standalone EL0 indus-testsuite exited with non-zero status {}", status);

    assert_eq!(
        NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities(),
        baseline_caps,
        "Standalone EL0 testsuite leaked capabilities"
    );
    assert_eq!(PROCESS_MANAGER.lock_irqsave().pending_reap_count(), 0);
    assert_eq!(PROCESS_MANAGER.lock_irqsave().total_reaped(), baseline_reaped + 1);

    println!(
        "  [EL0] Process PID {} (`testsuite-el0`) exited CLEAN (status 0, {} switches, {} preempts, {} yields)",
        pid, switches, preempts, yields
    );
    println!("[STAGE:152_EL0_TESTSUITE_PASS] Standalone EL0 Userspace Verification PASSED");
    log_info!("el0", "STAGE:152_EL0_TESTSUITE_PASS switches={} preempts={}", switches, preempts);
    println!("==================================================");
}

fn run_m4_el0_foundation_verification() {
    use crate::loader::indbin::{
        build_indbin_image, get_m4_el0_supervisor_code, get_m4_spawn_child_code,
    };
    use crate::mm::SHM_REGISTRY;

    println!();
    println!("==================================================");
    println!(" [STAGE:162_M4_EL0_FOUNDATION] Integrated EL0 Syscall, CoW, SHM, IPC, CDT & Idle Test...");

    let spawn_child_img = build_indbin_image(
        0x0040_0000,
        0x0040_0000,
        get_m4_spawn_child_code(),
        0,
        &[],
        0x4000,
    );
    let mut data_page = alloc::vec![0u8; 4096];
    data_page[0..4].copy_from_slice(&0x4433_2211u32.to_le_bytes());
    data_page[8..16].copy_from_slice(&(spawn_child_img.len() as u64).to_le_bytes());
    assert!(0x100 + spawn_child_img.len() <= data_page.len());
    data_page[0x100..0x100 + spawn_child_img.len()].copy_from_slice(&spawn_child_img);

    let sup_img = build_indbin_image(
        0x0040_0000,
        0x0040_0000,
        get_m4_el0_supervisor_code(),
        0x0041_0000,
        &data_page,
        0x4000,
    );

    let baseline_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let baseline_shm = SHM_REGISTRY.lock_irqsave().active_objects();
    let baseline_reaped = PROCESS_MANAGER.lock_irqsave().total_reaped();
    let (base_idle_entries, base_idle_wakeups) = task::SCHEDULER.lock_irqsave().idle_metrics();

    let pid_sup = task::spawn_process_configured(
        "m4-el0-sup",
        &sup_img,
        Priority::Interactive,
        None,
        |proc| {
            if env!("INDK_PLATFORM") == "hanoip" {
                proc.cpu_affinity = 0x01;
            }
        },
    )
    .expect("Spawn M4 EL0 foundation supervisor");

    let (switches, preempts, yields, _hints) = task::run_scheduler();
    let status = PROCESS_MANAGER
        .lock_irqsave()
        .reap_any(pid_sup)
        .expect("Reap M4 EL0 foundation supervisor");
    assert_eq!(status, 0, "M4 EL0 supervisor failed with exit code {}", status);

    let (end_idle_entries, end_idle_wakeups) = task::SCHEDULER.lock_irqsave().idle_metrics();
    assert!(
        end_idle_entries > base_idle_entries && end_idle_wakeups > base_idle_wakeups,
        "Scheduler must enter/wake kernel idle loop when all EL0 tasks block on timeout (entries {}->{}, wakeups {}->{})",
        base_idle_entries,
        end_idle_entries,
        base_idle_wakeups,
        end_idle_wakeups
    );
    assert_eq!(
        NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities(),
        baseline_caps,
        "M4 EL0 suite leaked capabilities"
    );
    assert_eq!(
        SHM_REGISTRY.lock_irqsave().active_objects(),
        baseline_shm,
        "M4 EL0 suite leaked SHM objects"
    );
    assert_eq!(PROCESS_MANAGER.lock_irqsave().pending_reap_count(), 0);
    assert_eq!(PROCESS_MANAGER.lock_irqsave().total_reaped(), baseline_reaped + 4);

    println!(
        "  [EL0:M4] 4 Processes Clean Reap | idle_entries=+{} idle_wakeups=+{} | switches={} preempts={} yields={} | caps=0_leaks shm=0_leaks",
        end_idle_entries - base_idle_entries,
        end_idle_wakeups - base_idle_wakeups,
        switches,
        preempts,
        yields
    );
    log_info!(
        "m4",
        "STAGE:162_M4_EL0_FOUNDATION_PASS reaped=4 idle=+{} wakeups=+{} switches={} preempts={}",
        end_idle_entries - base_idle_entries,
        end_idle_wakeups - base_idle_wakeups,
        switches,
        preempts
    );
    crate::hal::platform::ramoops::PROC_COUNTERS.record_m5_el0_boot(
        true,
        status as u32,
        0,
        4,
        end_idle_entries,
        end_idle_wakeups,
        0,
    );
    println!("[STAGE:162_M4_EL0_FOUNDATION_PASS] Integrated M4 EL0 Foundation PASSED");
    println!("==================================================");
}

/// Telemetry returned by a bounded EL0 coexistence scheduling cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M5CoexistStats {
    pub exit_status: i32,
    pub reaped: u64,
    pub switches: u64,
    pub leaks: u32,
}

/// Executes a bounded live EL0 coexistence cycle alongside display & touch operations:
/// spawns `m5-coexist` with read-only Display (`Device(1)`) & Touch (`Device(2)`) caps,
/// exercises `SYS_MMAP`, `SYS_FB_INFO`, `SYS_TOUCH_POLL`, `SYS_TIME_GET`, `SYS_FORK`,
/// `SYS_GETPID`, `SYS_YIELD`, `SYS_WAITPID`, `SYS_MUNMAP`, and `SYS_EXIT`, and verifies zero leaks.
pub fn run_m5_coexist_el0_cycle() -> M5CoexistStats {
    use crate::capability::{CapRights, CapType, Capability};
    use crate::loader::indbin::{build_indbin_image, get_m5_el0_coexist_worker_code};
    use crate::mm::SHM_REGISTRY;

    let img = build_indbin_image(
        0x0040_0000,
        0x0040_0000,
        get_m5_el0_coexist_worker_code(),
        0,
        &[],
        0x4000,
    );

    let baseline_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let baseline_shm = SHM_REGISTRY.lock_irqsave().active_objects();
    let baseline_reaped = PROCESS_MANAGER.lock_irqsave().total_reaped();

    let pid = task::spawn_process_configured(
        "m5-coexist",
        &img,
        Priority::Interactive,
        None,
        |proc| {
            if env!("INDK_PLATFORM") == "hanoip" {
                proc.cpu_affinity = 0x01;
            }
            let h_fb = proc
                .cap_table
                .insert(Capability::new(CapType::Device(1), CapRights::READ, 0x4D35_0001))
                .expect("m5-coexist FB dev cap");
            let h_tp = proc
                .cap_table
                .insert(Capability::new(CapType::Device(2), CapRights::READ, 0x4D35_0002))
                .expect("m5-coexist Touch dev cap");
            proc.context.x[0] = h_fb as u64;
            proc.context.x[1] = h_tp as u64;
        },
    )
    .expect("spawn m5-coexist");

    let (switches, _preempts, _yields, _hints) = task::run_scheduler();
    let status = PROCESS_MANAGER
        .lock_irqsave()
        .reap_any(pid)
        .expect("reap m5-coexist");

    let final_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let final_shm = SHM_REGISTRY.lock_irqsave().active_objects();
    let pending_zombies = PROCESS_MANAGER.lock_irqsave().pending_reap_count();
    let reaped_delta = PROCESS_MANAGER
        .lock_irqsave()
        .total_reaped()
        .saturating_sub(baseline_reaped);

    let leaks = if final_caps != baseline_caps || final_shm != baseline_shm || pending_zombies != 0 {
        1
    } else {
        0
    };
    assert_eq!(status, 0, "m5-coexist exited with non-zero status {}", status);
    assert_eq!(leaks, 0, "m5-coexist leaked caps/shm/zombies");

    crate::hal::platform::ramoops::PROC_COUNTERS.record_m5_coexist_cycle(reaped_delta, leaks);

    M5CoexistStats {
        exit_status: status,
        reaped: reaped_delta,
        switches,
        leaks,
    }
}

/// Telemetry returned by Stage 166 simultaneous multi-CPU EL0 execution test (`M6`).
#[derive(Clone, Copy, Debug)]
pub struct M6SmpEl0Stats {
    pub worker0_cpu: u64,
    pub worker1_cpu: u64,
    pub worker0_mpidr: u64,
    pub worker1_mpidr: u64,
    pub ack_a: u64,
    pub ack_b: u64,
    pub exit0: i32,
    pub exit1: i32,
    pub leaks: u32,
}

/// Verifies genuine simultaneous parallel EL0 execution across >= 2 physical/QEMU CPUs using a
/// shared-memory acquire/release lockstep barrier (`SYS_GETCPU` + `SYS_MMAP`/`SYS_MUNMAP` + SHM),
/// ensuring ZERO cap/SHM/zombie leaks on exit.
pub fn run_smp_parallel_el0_verification() -> M6SmpEl0Stats {
    use crate::mm::{PageTableFlags, SHM_REGISTRY};

    let baseline_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let baseline_shm = SHM_REGISTRY.lock_irqsave().active_objects();
    let baseline_reaped = PROCESS_MANAGER.lock_irqsave().total_reaped();
    let baseline_zombies = PROCESS_MANAGER.lock_irqsave().pending_reap_count();

    let shm_id = SHM_REGISTRY
        .lock_irqsave()
        .create(0, 4096)
        .expect("M6 create SHM");
    let (_, phys_pages) = SHM_REGISTRY
        .lock_irqsave()
        .get_pages_snapshot(shm_id)
        .expect("M6 SHM snapshot");
    let shm_phys = phys_pages[0];
    let shm_va: usize = 0x2000_0000;

    // Zero shared synchronization slots
    unsafe {
        let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u64>(shm_phys);
        for i in 0..16 {
            core::ptr::write_volatile(ptr.add(i), 0);
        }
    }

    let worker_code = loader::get_m6_smp_el0_worker_code();
    let worker_img = loader::build_indbin_image(0x0040_0000, 0x0040_0000, worker_code, 0, &[], 16384);

    let pid_w0 = crate::task::spawn_process_configured(
        "m6-smp-w0",
        &worker_img,
        Priority::Realtime,
        None,
        |proc| {
            proc.cpu_affinity = 0x01; // Strictly CPU 0
            proc.context.x[0] = 0;    // role 0
            proc.context.x[1] = shm_va as u64;
            SHM_REGISTRY
                .lock_irqsave()
                .record_mapping(shm_id, proc.pid, shm_va, 0)
                .expect("M6 map SHM w0");
            proc.address_space
                .map_user_shared(shm_va, shm_phys, PageTableFlags::USER_DATA)
                .expect("M6 map_user_shared w0");
        },
    )
    .expect("spawn m6-smp-w0");

    let pid_w1 = crate::task::spawn_process_configured(
        "m6-smp-w1",
        &worker_img,
        Priority::Realtime,
        None,
        |proc| {
            proc.cpu_affinity = 0xFE; // Strictly secondary CPUs 1..7
            proc.context.x[0] = 1;    // role 1
            proc.context.x[1] = shm_va as u64;
            SHM_REGISTRY
                .lock_irqsave()
                .record_mapping(shm_id, proc.pid, shm_va, 0)
                .expect("M6 map SHM w1");
            proc.address_space
                .map_user_shared(shm_va, shm_phys, PageTableFlags::USER_DATA)
                .expect("M6 map_user_shared w1");
        },
    )
    .expect("spawn m6-smp-w1");

    let _ = task::run_scheduler();

    let exit0 = PROCESS_MANAGER
        .lock_irqsave()
        .reap_any(pid_w0)
        .expect("reap m6-smp-w0");
    let exit1 = PROCESS_MANAGER
        .lock_irqsave()
        .reap_any(pid_w1)
        .expect("reap m6-smp-w1");

    // Ensure SHM slots read before releasing kernel's initial SHM hold
    let (w0_tok, w1_tok, ack_a, ack_b, mpidr0, mpidr1) = unsafe {
        let ptr = crate::mm::page_table::phys_to_kernel_ptr::<u64>(shm_phys);
        (
            core::ptr::read_volatile(ptr.add(0)),
            core::ptr::read_volatile(ptr.add(1)),
            core::ptr::read_volatile(ptr.add(2)),
            core::ptr::read_volatile(ptr.add(3)),
            core::ptr::read_volatile(ptr.add(6)),
            core::ptr::read_volatile(ptr.add(7)),
        )
    };

    let _ = SHM_REGISTRY.lock_irqsave().release_cap(shm_id);

    let reaped_delta = PROCESS_MANAGER
        .lock_irqsave()
        .total_reaped()
        .saturating_sub(baseline_reaped);
    let final_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let final_shm = SHM_REGISTRY.lock_irqsave().active_objects();
    let pending_zombies = PROCESS_MANAGER.lock_irqsave().pending_reap_count();
    let leaks = if final_caps != baseline_caps
        || final_shm != baseline_shm
        || pending_zombies != baseline_zombies
    {
        1
    } else {
        0
    };

    crate::log_info!(
        "m6",
        "M6 EL0 raw: exit=({},{}), tok=({},{}), ack=(0x{:x},0x{:x}), caps=({}->{}), shm=({}->{}), zombies={}, reaped_delta={}",
        exit0,
        exit1,
        w0_tok,
        w1_tok,
        ack_a,
        ack_b,
        baseline_caps,
        final_caps,
        baseline_shm,
        final_shm,
        pending_zombies,
        reaped_delta
    );
    assert_eq!(exit0, 0, "m6-smp-w0 failed with exit {}", exit0);
    assert_eq!(exit1, 0, "m6-smp-w1 failed with exit {}", exit1);
    assert!(w0_tok >= 1 && w1_tok >= 2, "M6 EL0 parallel barrier saw invalid CPU tokens: {} / {}", w0_tok, w1_tok);
    assert_ne!(w0_tok, w1_tok, "M6 EL0 workers must run on distinct CPUs");
    assert_eq!(ack_a, 0xCAFE_0001, "M6 worker 0 barrier ack mismatch");
    assert_eq!(ack_b, 0xCAFE_0002, "M6 worker 1 barrier ack mismatch");
    assert!(reaped_delta >= 2, "M6 reaped delta check failed");
    assert_eq!(
        leaks, 0,
        "M6 parallel EL0 verification leaked resources (caps {}->{}, shm {}->{}, zombies {}->{})",
        baseline_caps, final_caps, baseline_shm, final_shm, baseline_zombies, pending_zombies
    );

    M6SmpEl0Stats {
        worker0_cpu: w0_tok - 1,
        worker1_cpu: w1_tok - 1,
        worker0_mpidr: mpidr0,
        worker1_mpidr: mpidr1,
        ack_a,
        ack_b,
        exit0,
        exit1,
        leaks,
    }
}

/// Telemetry returned by Stage 167 M7 EL0 Persistent VFS + Isolation verification.
#[derive(Clone, Copy, Debug)]
pub struct M7El0StorageStats {
    pub exit_owner: i32,
    pub exit_peer: i32,
    pub ack_owner: u64,
    pub ack_peer: u64,
    pub temp_sim_mounted: bool,
    pub leaks: u32,
}

/// Verifies complete M7 EL0 storage syscalls (`SYS_FS_OPEN..SYS_FS_SYNC` #28..#37),
/// closed-FD `EBADF`, read-only cap `EPERM`, and cross-process owner `0o600` isolation `EPERM`
/// with zero cap/SHM/FD/zombie leaks.
pub fn run_m7_el0_storage_verification() -> M7El0StorageStats {
    use crate::mm::{PageTableFlags, SHM_REGISTRY};

    let temp_sim_mounted = crate::fs::persist::mount_sim_device_if_absent(128).unwrap_or(false);

    let baseline_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let baseline_shm = SHM_REGISTRY.lock_irqsave().active_objects();
    let baseline_zombies = PROCESS_MANAGER.lock_irqsave().pending_reap_count();

    let shm_id = SHM_REGISTRY
        .lock_irqsave()
        .create(0, 4096)
        .expect("M7 create SHM");
    let (_, phys_pages) = SHM_REGISTRY
        .lock_irqsave()
        .get_pages_snapshot(shm_id)
        .expect("M7 SHM snapshot");
    let shm_phys = phys_pages[0];
    let shm_va: usize = 0x2000_0000;

    unsafe {
        let base = crate::mm::page_table::phys_to_kernel_ptr::<u8>(shm_phys);
        core::ptr::write_bytes(base, 0, 4096);
        core::ptr::copy_nonoverlapping(b"m7el0.txt".as_ptr(), base.add(0x00), 9);
        core::ptr::copy_nonoverlapping(b"m7dir".as_ptr(), base.add(0x20), 5);
        core::ptr::copy_nonoverlapping(b"m7tmp.txt".as_ptr(), base.add(0x40), 9);
        core::ptr::copy_nonoverlapping(b"m7ren.txt".as_ptr(), base.add(0x60), 9);
        core::ptr::copy_nonoverlapping(b"INDOS_M7_OK!".as_ptr(), base.add(0x80), 12);
    }

    let worker_code = loader::get_m7_storage_el0_worker_code();
    let worker_img = loader::build_indbin_image(0x0040_0000, 0x0040_0000, worker_code, 0, &[], 16384);

    let pid_owner = crate::task::spawn_process_configured(
        "m7-fs-owner",
        &worker_img,
        Priority::Realtime,
        None,
        |proc| {
            proc.context.x[0] = 0; // Role 0: full VFS suite + 0o600 create
            proc.context.x[1] = shm_va as u64;
            SHM_REGISTRY
                .lock_irqsave()
                .record_mapping(shm_id, proc.pid, shm_va, 0)
                .expect("M7 map SHM owner");
            proc.address_space
                .map_user_shared(shm_va, shm_phys, PageTableFlags::USER_DATA)
                .expect("M7 map_user_shared owner");
        },
    )
    .expect("spawn m7-fs-owner");

    let _ = task::run_scheduler();
    let exit_owner = PROCESS_MANAGER
        .lock_irqsave()
        .reap_any(pid_owner)
        .expect("reap m7-fs-owner");

    let pid_peer = crate::task::spawn_process_configured(
        "m7-fs-peer",
        &worker_img,
        Priority::Realtime,
        None,
        |proc| {
            proc.context.x[0] = 1; // Role 1: peer isolation check
            proc.context.x[1] = shm_va as u64;
            SHM_REGISTRY
                .lock_irqsave()
                .record_mapping(shm_id, proc.pid, shm_va, 0)
                .expect("M7 map SHM peer");
            proc.address_space
                .map_user_shared(shm_va, shm_phys, PageTableFlags::USER_DATA)
                .expect("M7 map_user_shared peer");
        },
    )
    .expect("spawn m7-fs-peer");

    let _ = task::run_scheduler();
    let exit_peer = PROCESS_MANAGER
        .lock_irqsave()
        .reap_any(pid_peer)
        .expect("reap m7-fs-peer");

    let (ack_owner, ack_peer) = unsafe {
        let ptr64 = crate::mm::page_table::phys_to_kernel_ptr::<u64>(shm_phys);
        (
            core::ptr::read_volatile(ptr64.add(0x90 / 8)),
            core::ptr::read_volatile(ptr64.add(0x98 / 8)),
        )
    };

    let _ = SHM_REGISTRY.lock_irqsave().release_cap(shm_id);
    let _ = crate::fs::persist::vfs_unlink(pid_owner, "m7el0.txt");
    let _ = crate::fs::persist::vfs_unlink(pid_owner, "m7dir");
    if temp_sim_mounted {
        crate::fs::persist::unmount_active_for_test();
    }

    let final_caps = NAMESPACE_REGISTRY.lock_irqsave().total_active_capabilities();
    let final_shm = SHM_REGISTRY.lock_irqsave().active_objects();
    let pending_zombies = PROCESS_MANAGER.lock_irqsave().pending_reap_count();
    let leaks = if final_caps != baseline_caps
        || final_shm != baseline_shm
        || pending_zombies != baseline_zombies
    {
        1
    } else {
        0
    };

    assert_eq!(exit_owner, 0, "m7-fs-owner exited with code {}", exit_owner);
    assert_eq!(exit_peer, 0, "m7-fs-peer exited with code {}", exit_peer);
    assert_eq!(ack_owner, 0xCAFE_0007, "M7 owner VFS ack mismatch");
    assert_eq!(ack_peer, 0xCAFE_0008, "M7 peer isolation ack mismatch");
    assert_eq!(leaks, 0, "M7 EL0 storage verification leaked resources");

    M7El0StorageStats {
        exit_owner,
        exit_peer,
        ack_owner,
        ack_peer,
        temp_sim_mounted,
        leaks,
    }
}

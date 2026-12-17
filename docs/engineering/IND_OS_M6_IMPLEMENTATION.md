# IND OS — M6 Complete SMP, Multicore CPU Bring-Up & Parallel Runtime Implementation

- **Milestone:** `M6 — Complete SMP, Multicore CPU Bring-Up and Parallel Runtime`
- **Date:** `2026-12-16`
- **Git Baseline:** `81d3e05` (`main`) + preserved working tree (`M0..M5`, `BT-01`, frozen touch `29e34ad`, UFS protection `c98fa6d`)
- **Primary Targets:** QEMU `virt` ARM64 (`--smp 1/2/4`, GICv2, GICv3 EL1 & EL2) and Motorola Moto G60 (`hanoip` / Qualcomm SM7150, candidate build + non-destructive `fastboot boot`)

---

## 1. Objective & Architectural Changes

M6 replaces the single-core bring-up path and software-only SMP mock with genuine ARMv8 multicore infrastructure:

1. **Hardware Topology & PSCI Discovery (`kernel/src/mm/dtb.rs`, `kernel/src/arch/aarch64/psci.rs`, `kernel/src/smp/core.rs`):**
   - `dtb.rs`: Parses `/cpus/cpu@*` (`reg`, `device_type`, `enable-method`, `status`, `compatible`) and `/psci` (`method`, `cpu_on`, `cpu_off`) via `DtbCpuEnableMethod`, `DtbCpuInfo`, `DtbPsciConduit`, `DtbPsciInfo`, and `DtbInventory.{cpus,psci}` up to `MAX_CPUS = 8`.
   - `psci.rs`: Implements `PsciConduit::{Smc, Hvc}`, `resolve_conduit`, `psci_call`, `cpu_on`, `cpu_off`, `query_version`, and `query_affinity_info`.
   - `smp/core.rs`: Expands `MAX_CPUS` to `8` (supporting SM7150 `6x Kryo 470 Silver` + `2x Kryo 470 Gold` or fewer cores dynamically discovered from DTB without assuming all 8 exist), adds `CpuState::{Discovered, Starting, Online, Offline, Failed}`, heterogeneous cluster classification (`CpuClusterKind::{Little, Big, Homogeneous}`), logical-to-MPIDR mapping anchored on the boot CPU, and `available_mask`/`online_mask` tracking.
2. **Per-CPU Control Blocks, Secondary Stacks & Secondary Boot Trampoline (`kernel/src/arch/aarch64/percpu.rs`, `boot.s`, `smp/mod.rs`):**
   - `percpu.rs`: Provides `SECONDARY_STACK_SIZE = 128 * 1024`, `SECONDARY_STACKS`, 64-byte `SecondaryBootBlock` (`SECONDARY_BOOT_PARAMS`), 64-byte-aligned `PerCpu` (`PER_CPU_DATA`), O(1) `TPIDR_EL1` `current_cpu_id()`, pre-MMU-safe `current_kctx_ptr()`/`get_percpu()`, and `clean_dcache_range_poc`.
   - `boot.s`: Implements `_secondary_start` trampoline: handles EL2-to-EL1 drop (including `ICC_SRE_EL2` and `ICH_HCR_EL2`), programs `MAIR_EL1`, `TCR_EL1`, `TTBR0_EL1`, `TTBR1_EL1`, invalidates TLB (`tlbi vmalle1`), installs `VBAR_EL1` and `TPIDR_EL1`, enables caches/MMU in `SCTLR_EL1`, and branches to higher-half `secondary_cpu_main`.
   - `smp/mod.rs`: `initialize_hardware_smp` prepares D-cache PoC-cleaned `SecondaryBootBlock` parameters per secondary core, invokes `psci::cpu_on`, pets `qcom_watchdog::pet()` while polling `HW_SECONDARY_ACK` up to 150 ms, records real `MIDR_EL1`/`REVIDR_EL1`/`MPIDR_EL1` hardware IDs, and enables SMP scheduling when `online_cpus > 1`.
3. **Per-Core GICv2/GICv3 Interrupts & Hardware SGIs (`kernel/src/drivers/{gicv2.rs,gicv3.rs}`, `kernel/src/interrupts/mod.rs`, `kernel/src/smp/ipi.rs`):**
   - `gicv2.rs`: Added `GICD_SGIR`, lock-free `acknowledge_irq_lockfree`, `end_of_interrupt_lockfree`, `init_secondary_gicv2_cpu`, and `send_sgi_lockfree`.
   - `gicv3.rs`: Added `ACTIVE_GICR_SGI_BASES[8]` redistributor tracking per logical CPU, SGI `0..3` enablement, `encode_icc_sgi1r`, `send_sgi_to_mpidr`, and `init_secondary_gicv3_cpu`.
   - `interrupts/mod.rs`: Routes hardware SGIs (`irq < 16`) via `handle_hw_sgi_irq` (returning `false` so SGI wakeups do not burn scheduler time quantums), tracks per-CPU `local_ticks`, and restricts `SYSTEM_TICKS` increment strictly to Core 0 (`cpu_id == 0`).
   - `smp/ipi.rs`: Wires hardware SGI TX/RX/ACK channels (`Reschedule`, `TlbShootdown`, `CallStop`, `FunctionCall` with `0xBEEF_00xx` ping-back) alongside `service_pending_local_shootdown`.
4. **SMP Synchronization, Cross-Core TLB Shootdown & ASID Rollover (`kernel/src/sync/spinlock.rs`, `kernel/src/mm/{tlb.rs,asid.rs,address_space.rs}`):**
   - `spinlock.rs`: Updates `current_cpu_slot()` to use `percpu::current_cpu_id() % MAX_RANK_CPUS` on AArch64 bare-metal and optional TLS slot callbacks (`register_host_rank_slot_fn`) on host tests, keeping per-CPU `HELD_RANKS` lock-rank validation free of cross-core false positives.
   - `tlb.rs` & `asid.rs` & `address_space.rs`: Implements lock-free `SHOOTDOWN_REQ_SEQ` / `SHOOTDOWN_ACK_SEQ` cross-core TLB shootdown (`shootdown_remote_cpus` + `service_pending_local_shootdown`), real `current_cpu_id()` via `TPIDR_EL1`, and `alloc_asid_generational_smp()` coordinating remote CPU TLB invalidation outside global allocator/scheduler locks.
5. **Multicore Scheduler & Parallel EL0 Execution (`kernel/src/task/{process.rs,manager.rs,scheduler.rs,mod.rs}`, `kernel/src/syscall/mod.rs`, `kernel/src/arch/aarch64/user_trap.s`, `kernel/src/loader/{indbin.rs,mod.rs}`, `kernel/src/userspace/runtime.rs`, `kernel/src/verification.rs`):**
   - Expands `Scheduler::current` and `ticks_remaining` across 8 CPUs; adds `try_run_on_secondary_cpu`, `secondary_cpu_idle_loop`, `SYS_GETCPU` (`27`), `m6_smp_el0_worker` in `user_trap.s`, and kernel verification Stages `164` (`[STAGE:164_SMP_HW_TOPOLOGY_PSCI]`), `165` (`[STAGE:165_SMP_HW_IPI_TLB_SHOOTDOWN]`), and `166` (`[STAGE:166_SMP_PARALLEL_EL0]`).
   - Fixes two concurrency/memory bugs exposed by live 4-core EL0 execution during M6 bring-up plus a test-harness race:
     - `kernel/src/syscall/mod.rs` (`SYS_WAITPID`) & `kernel/src/userspace/runtime.rs`: Eliminated Rust Edition 2021 `if let` temporary lock-guard lifetime extension on `PROCESS_MANAGER.lock_irqsave()` across `SCHEDULER.block_current_and_schedule` -> `wait_in_idle_and_dispatch`.
     - `kernel/src/arch/aarch64/percpu.rs` & `kernel/src/mm/mmu_tests.rs`: Increased `SECONDARY_STACK_SIZE` from `32 KiB` to `128 KiB` (avoiding stack overflow between secondary stacks when `handle_syscall_slow` allocates large frames), and updated `mmu_tests.rs` heap isolation check to query live `HARDWARE_INVENTORY.lock_irqsave().heap_base` rather than a stale pre-growth `.bss` address.
     - `kernel/src/arch/aarch64/user_trap.s`: Added explicit notification synchronization (`x22` bit `2`) before forking Child 2 in `m4_el0_supervisor_start` so FIFO IPC arrival ordering (`0x101` before `0x102`) is deterministic on multicore SMP.

---

## 2. Files Modified or Added in M6

- **Architecture & Boot:** `kernel/src/arch/aarch64/mod.rs`, `kernel/src/arch/aarch64/boot.s`, `kernel/src/arch/aarch64/cpu.rs`, `kernel/src/arch/aarch64/percpu.rs` *(new)*, `kernel/src/arch/aarch64/psci.rs` *(new)*, `kernel/src/arch/aarch64/user_trap.s`
- **SMP & Interrupts:** `kernel/src/smp/core.rs`, `kernel/src/smp/ipi.rs`, `kernel/src/smp/runqueue.rs`, `kernel/src/smp/mod.rs`, `kernel/src/drivers/gicv2.rs`, `kernel/src/drivers/gicv3.rs`, `kernel/src/interrupts/mod.rs`, `kernel/src/sync/spinlock.rs`
- **Memory & MMU:** `kernel/src/mm/dtb.rs`, `kernel/src/mm/tlb.rs`, `kernel/src/mm/asid.rs`, `kernel/src/mm/address_space.rs`, `kernel/src/mm/mmu_tests.rs`
- **Scheduler, Syscall, EL0 & Telemetry:** `kernel/src/task/{process.rs,manager.rs,scheduler.rs,mod.rs}`, `kernel/src/syscall/mod.rs`, `kernel/src/loader/{indbin.rs,mod.rs}`, `kernel/src/userspace/runtime.rs`, `kernel/src/hal/platform/ramoops.rs`, `kernel/src/verification.rs`, `kernel/src/main.rs`
- **Host Concurrency Harness:** `tools/m6_smp_host_test.rs` *(new)*
- **Protected Baselines Preserved (`0` lines changed):** `kernel/src/drivers/{geni_spi,ilitek_tddi,touch_controller_core}.rs` (`29e34ad`) and `kernel/src/drivers/ufs_hanoip.rs` (`c98fa6d`).

---

## 3. Remaining Limitations & Honesty Boundary

1. **Physical Moto G60 (`ZD2225QGHM`) Live Silicon Confirmation:** `make kernel-hanoip` built cleanly (`target/indos-hanoip-boot.img`, `3,444,736 B`, SHA-256 `b548f46f245c28b7ffe52d6b59822a76d55238a1878c33c065973a220a4ab251`), and temporary non-destructive `fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` completed `OKAY [10.226s]` with the device remaining booted 6 seconds later (`fastboot devices` empty). However, because `usb_dwc3` CDC-ACM serial output is deferred, live Kryo `discovered`/`online` core counts, per-core GICv3 redistributor SGI delivery, and on-device display/touch visual state on physical `ZD2225QGHM` require direct on-device Diagnostics inspection and are explicitly reported as **pending visual/Diagnostics confirmation** rather than claimed from QEMU or `fastboot` handoff alone.
2. **Next Milestone:** `M7` Complete `128 GB` UFS Storage & IndFS Persistence.

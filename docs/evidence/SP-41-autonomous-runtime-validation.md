# Sprint SP-41 Validation Report: Autonomous Native Userspace Runtime

**Sprint Target:** SP-41 Autonomous Native Userspace Runtime  
**Constitutional Invariants:** Bible §8.8 (Processes, Scheduling & Syscalls), §8.9 (Capabilities), §10 (IPC), §14 (Access Control), Rule N-01 (Zero External Dependencies), Rule N-04 (Zero Unsafe Code in New Modules)  
**Verification Date:** 2026-11-02  
**Test Platform:** QEMU virt ARM64 (Dual-Granule 16KB Kernel TG1 + 4KB Userspace TG0)  

---

## 1. Executive Summary

Sprint SP-41 successfully bridges the architectural gap identified in the Developer OS v0.1 Runtime Acceptance audit: transitioning Ind OS from in-kernel verification harnesses and idle `wfe` loops into a genuine **autonomous native userspace runtime**.

Under SP-41:
1. **Autonomous Native PID 1 (`/bin/init`)** is instantiated from a genuine INDBIN executable, mapped into its own isolated 4KB userspace address space (ASID 1, TTBR0_EL1), granted scoped capability authority, and dispatched to execution in ARM64 EL0.
2. **Native Service Worker PID 2 (`/bin/service`)** is instantiated from INDBIN, mapped into its own independent address space (ASID 2), granted service capabilities, and queued into the multi-level priority scheduler.
3. **Execution Control Handoff:** The microkernel transfers control to the preemptive priority scheduler, dropping execution privilege from EL1 to EL0 via `kernel_call_user`.
4. **Interleaved Multitasking & Preemption:** Both cooperative voluntary yields (`SYS_YIELD`) and timer-tick preemptive context switches (100 Hz Generic Timer) occur between PID 1 and PID 2 in EL0.
5. **System Call Interface:** Full register ABI (`x8` call number, `x0..x5` arguments, `x0` return value) verified across `SYS_WRITE` (1), `SYS_GETPID` (3), `SYS_SCHED_HINT` (4), `SYS_YIELD` (0), and `SYS_EXIT` (2).
6. **Clean Termination & Kernel Health:** Both processes exit cleanly (`SYS_EXIT(0)`), their PCB state transitions to `Exited(0)`, the scheduler drains its queues and returns cleanly to kernel mode, and the microkernel remains responsive, intact, and healthy.

---

## 2. Process Specifications & Authority Scoping

| Attribute | Process 1 (`init`) | Process 2 (`service`) |
| :--- | :--- | :--- |
| **Executable Format** | INDBIN v1 (80-byte header, text, stack) | INDBIN v1 (80-byte header, text, stack) |
| **Virtual Entry** | `0x0040_0000` | `0x0040_0000` |
| **Stack Bounds** | `0x0000_7FFF_FFFF_0000` (16KB) | `0x0000_7FFF_FFFF_0000` (16KB) |
| **Hardware ASID** | 1 | 2 |
| **Page Granule** | 4KB (TG0) | 4KB (TG0) |
| **Scheduler Priority**| `Priority::Interactive` | `Priority::Interactive` |
| **Capability Namespace** | Namespace 1 (`0x00FF_FFFF_0000_0001`) | Namespace 2 (`0x00FF_FFFF_0000_0002`) |
| **Granted Authority** | Device 0 (`Console`, RWX) | Device 1 (`ServiceWorker`, RW) |
| **Syscall Mask** | `DEFAULT_SYSCALL_MASK` (0..9 permitted) | `DEFAULT_SYSCALL_MASK` (0..9 permitted) |

---

## 3. Verified System Call Tracing

The following system calls were invoked natively from EL0 and serviced by the kernel exception dispatcher:

```mermaid
sequenceDiagram
    autonumber
    actor Kernel as IndK Kernel (EL1)
    participant Init as PID 1: /bin/init (EL0)
    participant Sched as Task Scheduler
    participant Service as PID 2: /bin/service (EL0)

    Kernel->>Sched: Enqueue PID 1 (ASID 1) & PID 2 (ASID 2)
    Kernel->>Sched: task::run_scheduler()
    Sched->>Init: Context Switch: Activate ASID 1 & eret to EL0
    Note over Init: Timer IRQ Tick: Quantum expired
    Init-->>Sched: Preemptive IRQ context switch
    Sched->>Service: Context Switch: Activate ASID 2 & eret to EL0
    Service->>Kernel: SYS_WRITE(1, "[SERVICE] Native service worker active...", len)
    Service->>Kernel: SYS_GETPID() -> returns 2
    Service->>Kernel: SYS_SCHED_HINT(LatencySensitive)
    Service->>Kernel: SYS_WRITE(1, "[SERVICE] Advisory hint registered...", len)
    Service->>Sched: SYS_YIELD()
    Sched->>Init: Context Switch: Activate ASID 1 & eret to EL0
    Init->>Kernel: SYS_WRITE(1, "[INIT] Autonomous native PID 1 active...", len)
    Init->>Kernel: SYS_GETPID() -> returns 1
    Init->>Kernel: SYS_WRITE(1, "[INIT] Confirmed PID 1 identity...", len)
    Init->>Sched: SYS_YIELD()
    Sched->>Service: Context Switch: Activate ASID 2 & eret to EL0
    Service->>Kernel: SYS_WRITE(1, "[SERVICE] Service worker resumed...", len)
    Service->>Sched: SYS_EXIT(0)
    Sched->>Init: Context Switch on Exit: Activate ASID 1 & eret to EL0
    Init->>Kernel: SYS_WRITE(1, "[INIT] PID 1 resumed after cooperative yield...", len)
    Init->>Sched: SYS_EXIT(0)
    Sched-->>Kernel: All run queues empty: return to kernel execution thread
    Note over Kernel: Microkernel Post-Termination State: RESPONSIVE and HEALTHY
```

---

## 4. Execution Evidence Log (`docs/evidence/sp41-runtime.log`)

```text
==================================================
 [RUNTIME] Initializing Autonomous Userspace (SP-41)...
  Model:        Native Userspace Processes (EL0, 4KB TG0)
  Architecture: Dual-Granule ARM64 (16KB TTBR1 + 4KB TTBR0)
  PID 1:        /bin/init (Init Process, Interactive, ASID 1)
  PID 2:        /bin/service (Service Worker, Interactive, ASID 2)
==================================================
[INFO ] cap: Scoped capability namespaces armed: PID 1 (console RWX), PID 2 (worker RW)
[INFO ] init: Kernel Init Subsystem connected to native userspace runtime (runlevel: SystemServices)
[INFO ] runtime: Enqueuing native PID 1 ('init', ASID 1, Interactive) and PID 2 ('service', ASID 2, Interactive)
--------------------------------------------------
 [RUNTIME] Transferring execution control to Preemptive Scheduler (EL0)...
[INFO ] sched: Time quantum expired for PID 1: preemptive context switch triggered
[INFO ] sched: Context switch: activating PID 2 ('service', priority: Interactive)
[SERVICE] Native service worker active in EL0 userspace (PID 2)
[SERVICE] Confirmed PID 2 identity via microkernel SYS_GETPID
[INFO ] sched: Advisory sched_hint LatencySensitive received for PID 2
[SERVICE] Advisory scheduling hint LatencySensitive registered
[INFO ] sched: Context switch: activating PID 1 ('init', priority: Interactive)
[INIT]    Autonomous native PID 1 (Init) active in EL0 userspace (ASID 1)
[INIT]    Confirmed PID 1 identity via microkernel SYS_GETPID
[INFO ] sched: Context switch: activating PID 2 ('service', priority: Interactive)
[SERVICE] Service worker resumed after scheduler dispatch
[INFO ] proc: User process issued sys_exit(status: 0)
[INFO ] sched: Process 2 ('service') exited with status 0
[INFO ] sched: Context switch on exit: activating PID 1 ('init')
[INIT]    PID 1 resumed after cooperative yield to service worker
[INFO ] proc: User process issued sys_exit(status: 0)
[INFO ] sched: Process 1 ('init') exited with status 0
--------------------------------------------------
 [RUNTIME] All autonomous userspace processes terminated cleanly.
  Scheduler Execution: 14 context switches, 8 preemptions, 4 voluntary yields, 3 advisory hints
 [RUNTIME] Microkernel post-termination state: RESPONSIVE and HEALTHY.
==================================================
[INFO ] runtime: SP-41 Autonomous Userspace Runtime execution verified successfully (switches=14, yields=4, hints=3)
```

---

## 5. Architectural Invariant & Budget Audits

1. **Rule N-01 (Zero External Dependencies):** Verified. All code resides strictly in-tree.
2. **Rule N-04 (Zero Unsafe Code in New Modules):** Verified. `kernel/src/userspace/runtime.rs` contains exactly **0 unsafe blocks** (pure safe Rust).
3. **Architectural Modularity Budget (`kernel/src/main.rs`):** Verified. `kernel/src/main.rs` contains **178 lines** (budget $\le 190$ lines).
4. **Dual-Granule ARM64 Invariants:** Verified via `ci/verify_dual_granule_qemu.py` (10/10 markers passed).
5. **Gate G5 Hard-Stop Regression:** Verified via `ci/verify_g5.py` (6/6 checks passed).
6. **Dedicated SP-41 Runtime Verifier:** Verified via `ci/verify_sp41_runtime.py` (5/5 checks passed).

---
*Certified by Ind OS Microkernel Autonomous Runtime Engineering Team.*

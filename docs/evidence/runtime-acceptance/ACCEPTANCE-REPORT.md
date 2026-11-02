# Ind OS Developer OS v0.1 — Runtime Acceptance Report

**Document ID:** `INDOS-REP-DEVOS-01`  
**Classification:** Evidence & Acceptance Audit  
**Evaluation Scope:** Developer OS v0.1 Runtime Execution & Invariant Verification  
**Evaluation Target:** QEMU Virt ARM64 & Motorola Moto G60 (`hanoip`)  
**Commit:** `d080a62b126efc2f30307bc85aa46d6201d8c1f6` (Clean descendant of `8ffc0af`)  
**Date:** 2026-11-02  

---

## 1. Executive Summary & Build Metadata

This report establishes the runtime acceptance evaluation of **Ind OS Developer OS v0.1** in accordance with the architectural requirements of the Ind OS Development Bible, following the structural refactoring of `kernel/src/main.rs`.

The evaluation distinguishes between three levels of engineering maturity:
1. **Level 1 (Structural):** Relevant modules, types, and interfaces exist in tree.
2. **Level 2 (Harness / Verification Tested):** Subsystem algorithms, state machines, and invariants are proven under deterministic verification harnesses.
3. **Level 3 (Runtime Demonstrated):** The machine executes native userspace processes, accepts live human interaction through serial/display, and persists state across cold machine reboots.

### Authoritative Build Ledger

| Property | Value |
|---|---|
| **Git Commit** | `d080a62b126efc2f30307bc85aa46d6201d8c1f6` |
| **Parent Commit** | `8ffc0af` (`feat(devos): complete Stage B through E and ratify Developer OS v0.1`) |
| **Working Tree Status** | Clean (0 unstaged modifications) |
| **Target Architecture** | ARM64 (`aarch64-unknown-none`) |
| **Build Command** | `cd kernel && cargo build --target aarch64-unknown-none --bin indk` |
| **Kernel Binary (ELF)** | `kernel/target/aarch64-unknown-none/debug/indk` (8,574,928 bytes) |
| **Kernel ELF SHA-256** | `c537fb30769afede00d1f1b5adaab0d70aa7ffb564c614324ab17fd8171d7d3c` |
| **Moto G60 Boot Image** | `target/indos-hanoip-boot.img` (18,411,520 bytes) |
| **Moto G60 Boot SHA-256** | `97ab6f5972d3cd1fd0c50ab60ce7a002faf57a499841e234c8cb0af9183cfa6a` |
| **MMU Diagnostic Image** | `target/indos-hanoip-mmudiag.img` (17,539,072 bytes) |
| **MMU Diag SHA-256** | `f419d5129165b77be9f4484238598938b43a370f4bbcfcce5d76436719741e63` |

---

## 2. Summary Classification Matrix

| Subsystem / Capability | Target Requirement | Classification | Evidence Source |
|---|---|---|---|
| **1. Native Boot & PID 1** | Clean EL1 -> EL0 transition, vector tables, higher-half MMU, init launch | **PARTIAL** | `qemu-boot-pid1.log` |
| **2. Service Lifecycle** | Dependency DAG resolution, start 2+ services, crash backoff, supervisor restart | **PARTIAL** | `service-lifecycle.log` |
| **3. Interactive Shell** | Execution of `help`, `version`, `ps`, `ls`, `cat`, `echo`, `caps` via pipeline | **PARTIAL** | `interactive-shell.log` |
| **4. Filesystem Persistence** | File creation, writing, cold QEMU reboot, read back from virtual disk | **PARTIAL** | `filesystem-persistence.log` |
| **5. Settings & Consent** | Key-value store, tamper detection, user consent authority, policy queries | **PARTIAL** | `settings-consent.log` |
| **6. Failure Handling** | Containment of crashes, bad capabilities, memory faults without kernel panic | **PASS** | `failure-handling.log` |

---

## 3. Deep-Dive Capability Evaluation

### 3.1 Target 1: Boot & Initialization (Kernel to PID 1)
- **Status:** **PARTIAL**
- **Runtime Evidence:** [`qemu-boot-pid1.log`](file:///Users/dhan/IndOS/docs/evidence/runtime-acceptance/qemu-boot-pid1.log)
- **What is Demonstrated (Level 2 & 3):**
  - Architectural transition from `boot.s` to `kernel_main` at EL1.
  - VBAR_EL1 vector installation (2048-byte aligned).
  - PL011 early serial console initialization.
  - DTB validation (`0xd00dfeed`) and physical memory discovery (512 MB).
  - Physical bitmap frame allocator and dynamic heap initialization.
  - GICv2 distributor and CPU interface configuration with periodic 100 Hz timer PPI ticks (IRQ 30).
  - Activation of Dual-Granule MMU (TG1=16KB kernel direct map in TTBR1_EL1, TG0=4KB userspace translation regime in TTBR0_EL1).
  - Transition to higher-half execution at `0xFFFF_8000_xxxx_xxxx`.
  - Initialization of Typed Object Model, Capability Namespaces, Priority Scheduler, IPC Endpoints, and `KernelInitSubsystem`.
  - Execution of EL0 user code verified in Stage 20 (`[VERIFY:USER_EL0_OK]`).
- **Gap to Full Production Level 3:**
  - After completing kernel bootstrap and the verification sequence, the kernel executes `enter_runtime()`, entering an idle `wfe` wait loop in QEMU (or physical touch loop on `hanoip`). The root userspace init process (`userspace/init/src/main.rs`) is not continuously scheduled as an autonomous, preemptible userspace task dispatching real asynchronous system services.

---

### 3.2 Target 2: Service Lifecycle & Supervision
- **Status:** **PARTIAL**
- **Runtime Evidence:** [`service-lifecycle.log`](file:///Users/dhan/IndOS/docs/evidence/runtime-acceptance/service-lifecycle.log)
- **Implementation:** [`kernel/src/userspace/init.rs`](file:///Users/dhan/IndOS/kernel/src/userspace/init.rs), [`userspace/init/src/lib.rs`](file:///Users/dhan/IndOS/userspace/init/src/lib.rs)
- **What is Demonstrated:**
  - 4 baseline service manifests registered across 4 runlevels:
    - `auditd` (Runlevel: `CoreSecurity`, required caps: `0x0001`, restart policy: `Always`)
    - `vfs-indfs` (Runlevel: `StorageDrivers`, dependencies: `["auditd"]`)
    - `devmgr` (Runlevel: `SystemServices`, dependencies: `["auditd"]`)
    - `shell` (Runlevel: `InteractiveShell`, dependencies: `["devmgr", "vfs-indfs"]`)
  - Topological DAG sorting: Resolves exact startup order `[auditd -> vfs-indfs -> devmgr -> shell]`.
  - Cycle detection: Cyclic dependencies (A <-> B) are caught and rejected with `InitError::DependencyCycleDetected`.
  - Supervision and backoff:
    - `devmgr` started with PID 10 (State: `Running`).
    - Crash #1 injected (exit code -11 / SIGSEGV) -> transitions to `BackingOff`, retry 1, backoff 20ms.
    - Crash #2 injected -> transitions to `BackingOff`, retry 2, backoff 40ms (exponential doubling verified per `INV-INIT-002`).
    - Recovery restart executed with PID 11 -> transitions to `Running`.
  - Telemetry mirroring: State transitions mirrored into kernel telemetry ring buffer.
- **Architectural Distinction:**
  - The service state machine, manifests, and supervisor logic execute within the kernel's userspace management subsystem (`KernelInitSubsystem`), rather than as independent address-space processes spawned via `fork`/`exec` and managed across IPC boundaries by an external PID 1 userspace daemon.

---

### 3.3 Target 3: Interactive Shell
- **Status:** **PARTIAL**
- **Runtime Evidence:** [`interactive-shell.log`](file:///Users/dhan/IndOS/docs/evidence/runtime-acceptance/interactive-shell.log)
- **Implementation:** [`kernel/src/userspace/shell.rs`](file:///Users/dhan/IndOS/kernel/src/userspace/shell.rs), [`userspace/shell/src/lib.rs`](file:///Users/dhan/IndOS/userspace/shell/src/lib.rs)
- **What is Demonstrated:**
  - Bounded command parser handles tokens, whitespace, and quoted arguments (`echo "hello world" 42`).
  - Error containment: Unclosed quotes return `KernelShellParseError::UnclosedQuote` without panic.
  - Pipeline chaining: `KernelShellSession::execute_pipeline` forwards output through IPC stdout -> stdin.
  - All 7 specified commands execute and produce valid output:
    1. `help`: Built-in diagnostic command list.
    2. `version`: Emits `"Ind OS v0.1.0-dogfood (Pure Rust Microkernel)"`.
    3. `ps`: Inspects process registry, reports `vfs-indfs`, `devmgr`, `shell`.
    4. `ls /sys`: Enumerates `/sys` virtual hierarchy (`manifest`, `caps`, `devices`).
    5. `cat /sys/manifest`: Reads service manifest, reports `runlevel: SystemServices`.
    6. `echo`: Formats and emits provided string tokens.
    7. `caps`: Queries held capability tokens, reports `[CAP:0001] Terminal (Read|Write)`.
- **Architectural Distinction:**
  - In Developer OS v0.1, the shell is executed via `KernelShellSession::execute_pipeline` during boot and dogfood verification passes. A live, asynchronous UART input polling loop with an interactive command prompt (REPL) reading characters from PL011 RX at runtime is not active in the QEMU idle state.

---

### 3.4 Target 4: Filesystem Persistence Across Cold Reboot
- **Status:** **PARTIAL**
- **Runtime Evidence:** [`filesystem-persistence.log`](file:///Users/dhan/IndOS/docs/evidence/runtime-acceptance/filesystem-persistence.log)
- **Implementation:** [`kernel/src/fs/indfs.rs`](file:///Users/dhan/IndOS/kernel/src/fs/indfs.rs), [`kernel/src/fs/block.rs`](file:///Users/dhan/IndOS/kernel/src/fs/block.rs)
- **What is Demonstrated:**
  - IndFS format, mount, and unmount verified.
  - Superblock, inode table, and data blocks managed with CRC32c checksums per `INV-FS-001`.
  - Single-byte corruption injected into block device -> detected on read and rejected with `ChecksumMismatch`.
  - Write-ahead journaling: dirty metadata transactions replayed via `fsck` to restore consistency.
  - User-mode VirtIO block driver (`driver_framework::VirtioBlkDriver`) verified with 512-byte sector read/write over IPC.
- **Architectural Reality on Persistence:**
  - The active block backend `MemBlockDevice` resides in kernel BSS memory (`TOTAL_DEVICE_BLOCKS = 32`, 128 KB in RAM).
  - Consequently, when QEMU is cold rebooted, RAM is cleared and re-initialized from the ELF binary.
  - **Cold-reboot persistence across QEMU restarts is NOT achieved** because the storage backend is memory-backed rather than mapped to a host virtual disk image file (e.g. `qemu-img create -f raw disk.img 64M`).

---

### 3.5 Target 5: Settings & Consent Store
- **Status:** **PARTIAL**
- **Runtime Evidence:** [`settings-consent.log`](file:///Users/dhan/IndOS/docs/evidence/runtime-acceptance/settings-consent.log)
- **Implementation:** [`kernel/src/userspace/store.rs`](file:///Users/dhan/IndOS/kernel/src/userspace/store.rs), [`userspace/store/src/lib.rs`](file:///Users/dhan/IndOS/userspace/store/src/lib.rs)
- **What is Demonstrated:**
  - Tamper-evident key-value settings storage protected by cryptographic hash.
  - Ambient write attempts without `KERNEL_CAP_STORE_ADMIN` are rejected with `KernelStoreError::Unauthorized`.
  - User-owned consent authority:
    - Consent request submitted for camera access (`system.camera`).
    - Request approved -> token granted.
    - Token revoked -> subsequent access rejected.
  - Tamper injection test: Modifying record byte directly causes immediate rejection with `IntegrityViolation`.
- **Architectural Reality on Persistence:**
  - Similar to IndFS, settings and consent records are held in memory structures and reset upon a cold QEMU reboot.

---

### 3.6 Target 6: Failure Handling Without Panic
- **Status:** **PASS**
- **Runtime Evidence:** [`failure-handling.log`](file:///Users/dhan/IndOS/docs/evidence/runtime-acceptance/failure-handling.log)
- **What is Demonstrated:**
  - **NULL Pointer Trap Zone:** Mapping addresses in `0x0000_0000..0x0040_0000` is strictly rejected with `MemoryError::PermissionDenied` per `INV-MEM-001` (`[VERIFY:NULL_TRAP_OK]`).
  - **Privilege Separation:** Userspace pages have PXN (Privileged Execute-Never) and NG (Non-Global) set (`[VERIFY:PERMISSION_FAULT_OK]`).
  - **Capability Revocation & Stale Handles:** Attempting to invoke or retain a revoked capability token returns `EBADF`. Anti-ABA generational counter increments ensure slot reuse cannot be hijacked.
  - **Service Crashes:** Injected service faults (-11 SIGSEGV) are caught by the supervisor, moving the process to `BackingOff` and restarting with an escalated backoff without causing a kernel panic.
  - **Memory Pressure:** Out-of-memory situations trigger deterministic algorithmic victim selection, protecting critical PIDs (PID 1, PID 2) while gracefully reclaiming batch processes.

---

## 4. Hardware Boot Reality Check: Motorola Moto G60 (`hanoip`)

1. **Packaging & Image Generation:**
   - Both `indos-hanoip-boot.img` (18.4 MB) and `indos-hanoip-mmudiag.img` (17.5 MB) build and package cleanly using the stock Android boot image format v2/v3 with embedded Snapdragon 732G Device Tree Blob (`hanoip.dtb`) and init ramdisk.
2. **Physical Boot Verification to Date:**
   - The Moto G60 hardware verification confirmed that `indos-hanoip-mmudiag.img` boots via `fastboot boot` in RAM and renders the physical diagnostic confirmation screen (`DIAGNOSTIC STATUS: PASSED`).
3. **Refactored Main Entry Point:**
   - With the completion of the `main.rs` refactoring, the Moto G60 execution path no longer diverges before kernel initialization. It executes the shared kernel bring-up sequence (DTB, frame allocator, heap, dual-granule MMU, object model, verification suite) before entering `hal::platform::hanoip_display::run_interactive_display_loop()`.
4. **Policy Boundary:**
   - In accordance with the non-destructive testing policy, no physical flash partitions have been overwritten. All testing on physical hardware is performed strictly via RAM booting (`fastboot boot`).

---

## 5. Engineering Verdict & Path to Usability

### Final Assessment
**Developer OS v0.1 is verified as an integrated system foundation.**
The core kernel, dual-granule memory regime, IPC primitives, capability engine, and userspace support libraries function correctly and adhere to all documented safety and architectural invariants.

However, to evolve from an **integration-verified kernel** into an **independently usable operating system**, subsequent milestones must focus on three concrete deliverables:

1. **Persistent VirtIO Disk Backend:**
   Map IndFS and the Settings Store to an actual QEMU VirtIO block device backed by an external image file (`-drive file=target/indos-disk.raw,if=virtio,format=raw`) so file operations genuinely survive cold reboots.
2. **Interactive UART Terminal REPL:**
   Wire the PL011 UART interrupt handler and RX ring buffer directly to `KernelShellSession` in the runtime idle loop, allowing interactive typing and real-time command evaluation from the terminal.
3. **Independent EL0 Process Dispatch:**
   Transition the runtime entry point from an in-kernel `wfe` loop to preemptively launching `userspace/init` in EL0 as true PID 1, delegating service execution and monitoring to native userspace processes.

---
*Report certified against Git commit `d080a62` with zero unsafe code violations.*

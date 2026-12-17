# IND OS — M4 Complete Implementation Report
## EL0 Execution, Syscall Infrastructure, Process Lifecycle, IPC, Shared Memory & Capability Security

- **Date:** `2026-12-15`
- **Git Baseline:** `81d3e05` (`main`) + preserved `M0..M3` and `BT-01` changes
- **Status:** **IMPLEMENTED & VERIFIED ON HOST (`96/96` M4 + `503/503` total) AND QEMU ARM64 (`[STAGE:162_M4_EL0_FOUNDATION_PASS]`)**
- **Hardware Separation:** Physical Moto G60 (`ZD2225QGHM` / `hanoip`) EL0 parity, `6 GiB` silicon DRAM, multi-core SMP, and full `128 GB` UFS storage utilization remain **UNVERIFIED / outside M4 scope**. Candidate `hanoip` images compiled and packaged cleanly.

---

## 1. Mission & Architectural Scope

M4 transforms IndK from an M3 single-milestone EL0 verification kernel into a complete single-core microkernel foundation capable of spawning, forking, isolating, communicating across, sharing memory between, revoking capabilities from, idling cleanly over, and reaping independent unprivileged EL0 processes while enforcing capability, policy, consent, and audit invariants at every syscall boundary.

---

## 2. Subsystems Implemented & Hardened

### A. Syscall Infrastructure & Safe User Memory Access
- **Complete Syscall Dispatch (`0..=26`):** `kernel/src/syscall/mod.rs` and `userspace/libindus/src/el0_abi.rs` synchronize the v1 AArch64 syscall ABI: `SYS_YIELD (0)`, `SYS_WRITE (1)`, `SYS_EXIT (2)`, `SYS_GETPID (3)`, `SYS_SCHED_HINT (4)`, `SYS_CAP_MINT (5)`, `SYS_CAP_REVOKE (6)`, `SYS_IPC_SEND (7)`, `SYS_IPC_RECV (8)`, `SYS_IPC_CALL (9)`, `SYS_WAITPID (10)`, `SYS_SPAWN (11)`, `SYS_FB_INFO (12)`, `SYS_TOUCH_POLL (13)`, `SYS_SHM_MAP (14)`, `SYS_TIME_GET (15)`, `SYS_IPC_REPLY (16)`, `SYS_NOTIFY_CREATE (17)`, `SYS_NOTIFY_SIGNAL (18)`, `SYS_NOTIFY_WAIT (19)`, `SYS_SHM_UNMAP (20)`, `SYS_MMAP (21)`, `SYS_MUNMAP (22)`, `SYS_CAP_DROP (23)`, `SYS_SHM_CREATE (24)`, `SYS_FORK (25)`, `SYS_ENDPOINT_CREATE (26)`.
- **Hardened `copy_from_user` / `copy_to_user` (`kernel/src/mm/address_space.rs`, `kernel/src/syscall/mod.rs`):**
  - Rejects NULL-trap addresses (`< USER_SPACE_START`), non-user/kernel high addresses (`>= USER_SPACE_END`), `checked_add` integer wraparounds, unmapped pages (`translate_4k`), and non-writable pages on write (`EFAULT`).
  - Two-pass page validation across cross-page boundaries before copying strictly via kernel `PHYS_DIRECT_MAP` (`phys_to_kernel_ptr`) — zero raw user-pointer dereference in EL1.
  - `copy_to_user` transparently resolves pending `PTE_COW` pages (`resolve_cow_if_needed`) so kernel deliveries (`SYS_IPC_RECV`, `SYS_IPC_REPLY`, `SYS_WAITPID`, `SYS_NOTIFY_WAIT`) into forked child buffers preserve parent/child isolation.

### B. Complete Process Lifecycle & Scheduler Idle Liveness
- **Process Creation, Fork, Spawn, Exit, Wait & Cleanup (`kernel/src/task/{process.rs, manager.rs, scheduler.rs, mod.rs}`):**
  - `SYS_FORK`: Snapshots live EL0 trap frame, clones `AddressSpace` with M3 CoW (`fork_cow`), duplicates capability table (`clone_fork_capabilities`) retaining `ShmRegistry` / `ObjectTable` references and CDT parent lineage, creates/populates child `NamespaceRegistry`, and returns `child_pid > 0` to parent and `0` in `child.context.x[0]`.
  - `SYS_SPAWN`: Accepts `CapType::Shm` payload (verified `validate_indbin` CRC32C/bounds), reads bytes via `PHYS_DIRECT_MAP` snapshot (`get_pages_snapshot`), enforces priority/sandbox inheritance (`sandbox_flag`), and launches child INDBIN process cleanly.
  - `SYS_WAITPID`: Supports both blocking wait (targeting a specific `pid` or `0` for any child) with `out_status_va` delivery and `SYS_WAIT_WNOHANG` nonblocking poll (`0` when live children exist, `ENOENT` when none match).
  - `cleanup_exiting_process_resources`: On exit or user fault, cancels blocked notification and endpoint waits (releasing orphaned transferred cap refs), fails any unconsumed one-shot `ReplyAuthority` client cleanly with `ECONNREFUSED`, unmaps/releases all `ShmRegistry` mappings & cap refs, clears remaining caps, and orphans live children to PID `0` + `reap_orphaned_zombies`.
- **Kernel Idle Task (`wait_in_idle_and_dispatch`) & Timeout Expiry:**
  - When all user processes block (`BlockScheduleOutcome::WaitIdle`), the scheduler deactivates `TTBR0_EL1`, increments `idle_entries`, unmasks IRQs (`daifclr #2`), and executes `wfi` in EL1 until timer/IRQ wakeup.
  - `handle_lower_el_irq` (`kernel/src/arch/aarch64/mod.rs`) and `wait_in_idle_and_dispatch` call `expire_timeouts(now_ticks)` (wired to `timer::read_interval()` / IRQ tick progression), cancelling expired waiters cleanly and waking blocked processes with `ETIMEDOUT` (`-110`) instead of terminating the system with `-11`.

### C. Virtual Memory Syscalls (`SYS_MMAP` / `SYS_MUNMAP`)
- `AddressSpace::mmap_anonymous` and `munmap_range` (`kernel/src/mm/address_space.rs`) implement private anonymous 4 KiB page mapping in `[USER_MMAP_BASE (0x0000_0001_0000_0000) .. USER_MMAP_LIMIT (0x0000_7FFF_FF00_0000))` up to `MAX_USER_MMAP_BYTES` (`64 MiB`).
- Enforces strict **W^X** at **both** `SYS_MMAP` and `AddressSpace::mmap_anonymous` (`PROT_WRITE | PROT_EXEC` rejected with `EACCES` / `PermissionDenied`), auto-placement via `find_free_user_range_from` when `va_hint == 0`, per-process `quota_frames` enforcement, zeroed physical pages allocated through `SLAB_ALLOCATOR`, and complete atomic rollback of mapped pages & pruned empty page tables on OOM.
- Supports `clone_cow` inheritance across `SYS_FORK` and clean PTE unmap + TLBI + table pruning on `SYS_MUNMAP` (or `SHM` unmap fallback when `va` matches an active `ShmMapping`).

### D. Multi-Waiter FIFO IPC & Notifications
- **Endpoints (`kernel/src/ipc/endpoint.rs`):** Upgraded to `MAX_ENDPOINTS = 64` with multi-waiter FIFO `sender_queue` / `receiver_queue`, `send_ex` / `recv_ex`, finite deadline & `IPC_FLAG_NONBLOCK` (`ETIMEDOUT` when nonblocking/unsatisfied), `cancel_pid`, and `destroy_endpoint_drain`.
- **`SYS_IPC_CALL` & `SYS_IPC_REPLY`:** Binds one-shot `ReplyAuthority { client_pid, expected_seq, ep_id }` onto server `Process::reply_target`; server reply validates matching `WaitingForReply { seq }` state (failing stale/orphaned callers with `ECONNREFUSED` and wrong/missing reply targets with `EBADF`), supports capability transfer in replies, and delivers packed 40-byte payload via safe `copy_to_user`.
- **Notifications (`kernel/src/ipc/notification.rs`):** Upgraded to `MAX_NOTIFICATIONS = 64`, OR-coalescing `pending_bits`, selective `clear_mask`, FIFO `waiters`, `signal_and_collect_wakes`, `wait_or_queue`, `cancel_pid`, and `destroy_notification_drain`.

### E. Shared Memory (`kernel/src/mm/shm.rs`)
- New `ShmRegistry` / `SHM_REGISTRY` (`LockRank::ShmRegistry = 7`) backed by refcounted M3 4 KiB physical subframes (`retain_4k`/`release_4k` via `SLAB_ALLOCATOR`/`FRAME_ALLOCATOR`).
- Separates `cap_refs` from active VA `mappings` (`(pid, virt_addr, cap_slot)`): objects are never destroyed while any mapping or capability reference remains (`finish_unmap_and_maybe_destroy` always runs **after** ASID-scoped PTE unmap + TLBI + table prune).
- Distinguishes **origin-root revocation** (`revoke_object = true`) from **sub-branch CDT revocation** (`revoke_object = false`): revoking a delegated branch unmaps & drops only mappings bound to the revoked branch slots without tearing down the creator's independent mapping.

### F. Capability Anti-ABA, CDT Revocation, Policy, Consent & Audit Rotation
- **Anti-ABA (`kernel/src/capability/{table.rs, namespace.rs}`):** `get`, `get_mut`, `revoke`, `revoke_with_objects`, and `NamespaceRegistry::revoke` strictly reject `gen == 0`; `destroy_namespace` passes real `make_cap_handle(h, gen)` handles; `NamespaceRegistry.namespaces` moved from fixed `[CapNamespace; 64]` stack struct to heap `Vec<CapNamespace>` removing both stack overflow and 64-namespace cap.
- **Cross-Process CDT Revocation (`SYS_CAP_REVOKE`):** Traverses live process capability tables using `(parent_pid, parent_handle)` lineage, drops slot handles (bumping generation), unmaps revoked `Shm` VA translations (`unmap_user_shared_exact`), drains blocked endpoint/notification waiters if origin root, updates `NAMESPACE_REGISTRY`, and logs `AuditEventType::CapabilityRevoke`.
- **Ranked Security Spine & Rotating Audit (`kernel/src/{sync/spinlock.rs, policy/mod.rs, consent/mod.rs, audit/log.rs}`):** `CONSENT_BROKER (10)`, `POLICY_ENGINE (11)`, `AUDIT_LOG (12)` are rank-checked IRQ-safe locks; `enforce_policy` + `AUDIT_LOG` gate privileged syscalls (`FORK`, `SPAWN`, `MMAP`, `SHM_CREATE`, `ENDPOINT_CREATE`, `NOTIFY_*`, `CAP_*`, `IPC_*`); `AuditLog::record_rotating` seals filled `128`-entry buffers into cryptographic `AuditCheckpoint` epochs without halting while preserving fail-closed `AuditLog::record()`.

---

## 3. Defects Caught & Fixed During M4 Integration

1. **Stack Overflow on `NamespaceRegistry::new()`:** `[CapNamespace; 64]` exceeded ~260 KiB on stack inside capability tests, corrupting `.bss` `TIMER_INTERVAL` at `0x403d_7c48` and causing timer IRQ storms; resolved by switching to dynamic `Vec<CapNamespace>`.
2. **Stage 60 Lock-Order Inversion:** `verification.rs` Stage 60 held `POLICY_ENGINE` (`11`) and `AUDIT_LOG` (`12`) while acquiring `CONSENT_BROKER` (`10`); resolved by enforcing `ConsentBroker -> PolicyEngine -> AuditLog`.
3. **Rust Match/If-Let Temporary Lock Guard Lifetime Traps (`syscall/mod.rs`):** `match NOTIFICATION_REGISTRY.lock_irqsave()...` (`SYS_NOTIFY_WAIT` / `SYS_NOTIFY_SIGNAL`) and `if let ... = SHM_REGISTRY.lock_irqsave().take_mapping_for_unmap(...)` (`SYS_SHM_UNMAP` / `SYS_MUNMAP` / `SYS_SHM_MAP`) kept temporary `SpinlockGuard` values alive across blocking `wait_in_idle_and_dispatch` (`SCHEDULER` rank 1) or second `SHM_REGISTRY` locks, caught immediately by bare-metal `[LOCK-RANK]` panics in Stage 162 and fixed by binding intermediate results before `match`/`if let`.
4. **Over-Eager SHM Destruction on Branch Revoke (`SYS_CAP_REVOKE`):** Passing `*root_flag` ("root of this revoke syscall") as `revoke_object` caused revoking a delegated branch cap `x24` to tear down the creator's parent cap `x21` mapping (`x23`); fixed using `is_origin_root = dropped.parent_handle.is_none() && dropped.parent_slot.is_none()`.
5. **VM-Layer W^X Gap (`address_space.rs`):** Enforced W^X inside `AddressSpace::mmap_anonymous` in addition to `SYS_MMAP`.

---

## 4. Files Modified & Added for M4

- **Kernel Core:** `kernel/src/sync/spinlock.rs`, `kernel/src/mm/shm.rs` *(new)*, `kernel/src/mm/mod.rs`, `kernel/src/mm/address_space.rs`, `kernel/src/ipc/endpoint.rs`, `kernel/src/ipc/notification.rs`, `kernel/src/ipc/mod.rs`, `kernel/src/task/process.rs`, `kernel/src/task/manager.rs`, `kernel/src/task/scheduler.rs`, `kernel/src/task/mod.rs`, `kernel/src/capability/table.rs`, `kernel/src/capability/namespace.rs`, `kernel/src/audit/log.rs`, `kernel/src/audit/mod.rs`, `kernel/src/policy/mod.rs`, `kernel/src/consent/mod.rs`, `kernel/src/syscall/mod.rs`, `kernel/src/arch/aarch64/mod.rs`, `kernel/src/arch/aarch64/user_trap.s`, `kernel/src/drivers/timer.rs`, `kernel/src/loader/indbin.rs`, `kernel/src/userspace/runtime.rs`, `kernel/src/verification.rs`.
- **Userspace ABI:** `userspace/libindus/src/el0_abi.rs`.
- **Verification & Documentation:** `tools/m4_el0_foundation_test.rs` *(new)*, `tools/m3_memory_scalability_test.rs`, `tools/m2_memory_recovery_test.rs`, `PROJECT_STATUS.md`, `IND_OS_DEVELOPMENT_ROADMAP.md`, `IND_OS_FOUNDATION_AUDIT.md`, `IND_OS_M4_IMPLEMENTATION.md` *(new)*, `IND_OS_M4_ACCEPTANCE_RESULTS.md` *(new)*.
- **Unchanged Protected Baselines:** `kernel/src/drivers/{geni_spi,ilitek_tddi,touch_controller_core}.rs` (`git diff 29e34ad` empty) and `kernel/src/drivers/ufs_hanoip.rs` (`git diff c98fa6d` empty).

---

## 5. Remaining Limitations Outside M4 Scope

1. **Moto G60 (`hanoip`) EL0 & SMP Parity:** `kernel/src/main.rs:215` still boots `hanoip` into the EL1 interactive display path on Kryo Core 0; EL0 execution and multi-core SMP on `hanoip` are intentionally separate milestones.
2. **Physical Silicon `ZD2225QGHM` Validation:** All M4 behavioral proofs are host and QEMU `virt` (`512M` + `6G`, `GICv2`/`GICv3`) verified only.
3. **`128 GB` UFS Storage Utilization:** Full SM7150 UFS 2.1 LUN discovery and `128 GB` partition/IndFS scaling remain a separate dedicated milestone.
4. **POSIX/Linux Compatibility:** Intentionally excluded per `DEC-001` / `Rule N-01`.

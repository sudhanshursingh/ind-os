# Gate G5 Live Verification & Multi-Daemon EL0 Revalidation Report (`SP-32..SP-40`, `DEF-001`, `DEBT-05`)

**Document ID:** `INDOS-G5-LIVE-REVAL-2026-11-29`  
**Phase:** Phase 5 — Userspace & the Developer OS (`SP-32..SP-40`, `SP-98..103` emulator multi-daemon track)  
**Policy Note (`DEBT-10`):** Purged Oct-27 `efe308b` stubs (`docs/evidence/SP-32..40-validation.md`, `ci/verify_sp32..40.py`) remain unrestored. Validation rests on real standalone crate tests, 5 genuine ARM64 EL0 `INDBIN` payloads running concurrently in Docker QEMU `11.0.3`, and release packaging.

## 1. Completed EL0 & Isolation Engineering (`DEF-001` & `DEBT-05` Closed in QEMU)

1. **Scheduler Blocking & Cross-Process IPC Rendezvous Fixes:**
   - Added dedicated `blocked_queue`, `block_current_and_schedule()`, and `wake_process()` in [scheduler.rs](file:///Users/dhan/IndOS/kernel/src/task/scheduler.rs), eliminating the previous spinlock double-acquire deadlock and lost blocked state.
   - Hardened `SYS_IPC_SEND`, `SYS_IPC_RECV`, `SYS_WRITE`, `SYS_FB_INFO`, `SYS_TOUCH_POLL`, `SYS_SHM_MAP`, `SYS_WAITPID`, `SYS_YIELD`, and `SYS_EXIT` in [syscall/mod.rs](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs): context-switch syscalls no longer overwrite restored destination `x[0]`; blocked cross-ASID IPC delivery validates user RW page permissions via `AddressSpace::translate()`; `Device(1)` (FB) and `Device(2)` (Touch) are strictly segregated; `SYS_SHM_MAP` rejects collisions over existing text/stack mappings; `SYS_WRITE` validates mapped user pages.
2. **Genuine Multi-Daemon EL0 Execution (`STAGE:155_EL0_MULTI_DAEMON_IPC_PASS`):**
   - Built standalone ARM64 EL0 `INDBIN` binaries (`0 unsafe` in `.rs` per `Rule N-04`, shared safe syscall trampoline in [el0_abi.rs](file:///Users/dhan/IndOS/userspace/libindus/src/el0_abi.rs) and [el0_daemon_rt.s](file:///Users/dhan/IndOS/userspace/libindus/el0_daemon_rt.s)):
     - `target/el0/initd.indbin` ([init/src/main.rs](file:///Users/dhan/IndOS/userspace/init/src/main.rs)): validates service DAG ordering, awaits `logd` ACK over `SYS_IPC_RECV`, reaps all 3 children via `SYS_WAITPID`.
     - `target/el0/devmgr.indbin` ([devmgr/src/main.rs](file:///Users/dhan/IndOS/userspace/devmgr/src/main.rs)): validates VirtIO descriptors, attenuates `CapRights` via `SYS_CAP_MINT`, verifies escalation denial (`EPERM`), delegates `LOG` & `SHM` capabilities to `uxd` via `SYS_IPC_SEND`, notifies `logd`.
     - `target/el0/uxd.indbin` ([ux/src/main.rs](file:///Users/dhan/IndOS/userspace/ux/src/main.rs), **`DEF-001`**): verifies zero ambient authority (`EBADF`), receives delegated caps, validates `EPERM` escalation & cross-device rejection, `EFAULT` RO-text / unmapped-read rejection & `EINVAL` SHM collision rejection, queries `SYS_FB_INFO` & `SYS_TOUCH_POLL`, executes `ux::CompositorEngine` damage composition, writes & verifies shared pixels in mapped TTBR0 `0x0060_0000` (`UXD1` header verified from EL1 DRAM), notifies `logd`.
     - `target/el0/logd.indbin` ([logd/src/main.rs](file:///Users/dhan/IndOS/userspace/logd/src/main.rs)): collects multi-sender IPC reports from `devmgr` and `uxd`, runs `indus_logd::LogBus` privacy redaction in EL0, notifies `initd`.
     - `target/el0/testsuite.indbin` (`STAGE:152_EL0_TESTSUITE_PASS`): executes all 5 journeys across Phase 5 crates, 100-cycle zero-leak soak, and `SP-96` ARM64 NEON parity.
3. **Obsolete EL1 Mirror Retirement (`DEBT-05`):**
   - Retired the 9 duplicate EL1 mirror files previously under `kernel/src/userspace/` (`init.rs`, `core_libs.rs`, `devmgr.rs`, `shell.rs`, `logd.rs`, `store.rs`, `devx.rs`, `qa.rs`, `quality.rs`) and replaced redundant EL1 checks in [verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs) with `STAGE:106_EL0_MIRRORS_RETIRED`.

## 2. Honest Residual Boundaries

- All Phase 5 + `uxd` EL0 daemons are verified on host crates and live Docker QEMU (`aarch64` Virt); physical Moto G60 (`hanoip`) EL0 execution and display/touch compositor bring-up remain unexecuted until explicit Founder RAM-boot approval.

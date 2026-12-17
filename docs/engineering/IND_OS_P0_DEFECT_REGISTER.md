# IND OS — Phase 0 Critical Defect Register (Review 2 Baseline)

- **Baseline Date:** `2026-12-12`
- **Git Commit:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`81d3e05`)
- **Working-Tree Status:** `56` modified files in `kernel/` (`+6750 / -1019`) + `tools/emulator_ui_test.rs` + docs/evidence deltas present from pre-audit Dec 8 work; **0 source edits** performed during Audit/Phase 0 planning/Review 2 refinement. Frozen `29e34ad` touch files (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`) remain untouched (`0 B` diff).

Every defect from the initial register is preserved intact with refinements required by Architecture Review 2.

---

## Summary Index

| ID | Subsystem | Defect Summary | Severity | Affected Platforms |
| :--- | :--- | :--- | :---: | :--- |
| **DEF-P0-01** | Arch / Exceptions | `ExceptionContext` `x0`/`x1` register clobbering in `common_exception_entry` | **Critical** | Both (`qemu`, `hanoip`) |
| **DEF-P0-02** | Sync / Interrupts | Non-IRQ-safe `.lock()` on IRQ-shared locks & missing lock-ordering hierarchy | **Critical** | Both (`qemu`, `hanoip`) |
| **DEF-P0-03** | Memory / Heap | `HeapAllocatorInner::alloc` ignores `_align > 16`; fixed `1 MiB` non-growable arena | **Critical** | Both (`qemu`, `hanoip`) |
| **DEF-P0-04** | Security / Caps | `CapTable` generation-`0` bypass & uninvalidated `CapFastCache` | **Critical** | QEMU (active), `hanoip` (`M5+`) |
| **DEF-P0-05** | Syscall / Mem | Direct EL1 dereference of user pointers & unvalidated `SYS_SHM_MAP` bounds | **Critical** | QEMU (active), `hanoip` (`M5+`) |
| **DEF-P0-06** | Loader | `INDBIN` `parse_header` unchecked `u64` overflow & checksum-only (no signature/manifest auth) | **High** | QEMU (active), `hanoip` (`M5+`) |
| **DEF-P0-07** | MM / ASID | `spawn_process_configured` bypasses `ASID_ALLOCATOR` (`pid as u16`); rollover never clears/acks | **Critical** | QEMU (active), `hanoip` (`M5+`) |
| **DEF-P0-08** | MM / Lifecycle | Unsafe `AddressSpace` lifecycle (no active-CPU tracking/`Drop`, frees before TLBI, kernel in `TTBR0`, unmasked `tlbi vaae1is`) | **Critical** | Both (`tlbi` Core 0; `AddressSpace` EL0) |
| **DEF-P0-09** | MM / Faults | Incomplete `handle_cow_fault_4k` (no BBM/refcount/tracking) & unreachable in fault path | **High** | QEMU, `hanoip` (`M5+`) |
| **DEF-P0-10** | MM / Teardown | `PageTableManager4K::teardown` ignores `2 MiB` blocks; `PageTableManager16K` lacks `teardown` | **Medium** | Both (`qemu`, `hanoip`) |
| **DEF-P0-11** | MM / Capacity | `256 MiB` DRAM cap, `1 GiB` frame bitmap cap, `MAX_SLAB_FRAMES=64` (`1 MiB`), dead `OOM_KILLER` | **High** | Both (`hanoip` wastes >5.75 GiB) |
| **DEF-P0-12** | Boot / Panic | `boot.s` blind DTB deref & dead panic label; `panic_exception` omits `ramoops::record_panic` & `DAIF` mask | **High** | Both (`ramoops` affects `hanoip`) |
| **DEF-P0-13** | Runtime / Parity | `kernel_main_higher_half` bypasses scheduler & EL0 runtime on `hanoip` (`main.rs:215`) | **Critical** | `hanoip` |
| **DEF-P0-14** | SMP / Arch | Software-only SMP (`MAX_CPUS=4`, no DTB PSCI `CPU_ON`), array-only IPI (`no ICC_SGI1R_EL1`), `KERNEL_SAVED_CONTEXT` `static mut` | **Critical** | Both (`hanoip` 7/8 cores offline) |
| **DEF-P0-15** | Security / IPC | `POLICY_ENGINE`/`AUDIT_LOG` absent from `syscall/`; `AuditLog` stops at 128 entries; cross-process cap leaks; `driver_framework` dead | **Critical** | Both (`qemu`, `hanoip` `M5+`) |
| **DEF-P0-16** | Sched / IPC | `block_current_and_schedule` kills all processes (`-11`) if last ready blocks; 1-waiter endpoints; stubbed `IPC_CALL`/`WAITPID`/`SPAWN` | **High** | QEMU, `hanoip` (`M5+`) |
| **DEF-P0-17** | Services | `services::telephony` `Dialing` call lifecycle ambiguity (`toggle_mute`/`end_active_call` failing at `telephony.rs:347`) | **High** | Both (`services_host_test` fails 86/87) |
| **DEF-P0-18** | Arch / Errata | `ICC_SRE_EL2` only sampled RO (`boot.s:48-54`), EL2/EL3 accessibility unverified; Kryo 470 Silver `2441007` disabled pending MIDR/errata proof | **High** | `hanoip` |
| **DEF-P0-19** | HAL / UI Split | Polled SPI/UFS/DWC3 (no GIC SPI ISRs / `WFI`), single-finger touch drop, unconfirmed hardware DFPS refresh vs `120 Hz` assumption, dual-UI & dead-crate duplication | **High** | Both (`hanoip` power/latency & maintainability) |

---

## Detailed Defect Entries (Grounded in Source Symbols & Lines)

### DEF-P0-01 — `ExceptionContext` `x0`/`x1` Register Clobbering
1. **File & Symbol:** `kernel/src/arch/aarch64/exceptions.s` (`vec_curr_el_*`, `common_exception_entry`), `kernel/src/arch/aarch64/mod.rs` (`ExceptionContext`, `handle_early_exception`).
2. **Lines:** `exceptions.s:23-90, 140-165, 186`; `arch/aarch64/mod.rs:24-34, 56-64`.
3. **Technical Explanation:** Vector stubs overwrite `x0` (`mov x0, #id`) before branching to `common_exception_entry`, and `common_exception_entry` overwrites `x1` twice (`add x1, x1, #304`, `mrs x1, elr_el1`) before `str x0, [sp, #0]` / `str x1, [sp, #8]`. On return (`line 186`), `ldp x0, x1, [sp, #0]` restores clobbered values.
4. **Trigger Conditions:** Any EL1 synchronous exception, FIQ, SError, `SP0` exception, or AArch32 lower-EL trap.
5. **Consequences:** False crash register dumps (`regs[0] == exception_id`, `regs[1] == elr_el1`) and corrupt register state on recoverable traps.
6. **Severity:** **Critical**.
7. **Affected Platforms:** Both (`qemu`, `hanoip`).
8. **Dependencies:** Milestone **`M1-A`**; must precede deep MMU/EL0 fault debugging.
9. **Corrective Approach:** Preserve `x0`/`x1` onto stack frame (or pass vector ID cleanly after saving `stp x0, x1, [sp, ...]` inside each 128-byte vector slot which fits up to 32 instructions) before writing `ExceptionContext`.
10. **Regression Tests:** Assembly offset/frame unit test + intentional EL1 trap canary confirming `regs[0..29]` preserve caller sentinel values.

---

### DEF-P0-02 — Non-IRQ-Safe Spinlocks & Unspecified Lock Hierarchy
1. **File & Symbol:** `kernel/src/sync/spinlock.rs` (`Spinlock::lock`, `lock_irqsave`), `kernel/src/interrupts/mod.rs` (`GIC`), `kernel/src/arch/aarch64/mod.rs` (`handle_lower_el_irq`), `kernel/src/syscall/mod.rs`, `kernel/src/ipc/mod.rs`.
2. **Lines:** `spinlock.rs:27-39, 55-71`; `interrupts/mod.rs:176, 193, 198`; `arch/aarch64/mod.rs:81-82, 105, 107, 109`; `syscall/mod.rs:425, 505, 578, 687`; `ipc/mod.rs:22-26`.
3. **Technical Explanation:** `Spinlock::lock()` leaves `DAIF.I` unmasked, yet IRQ handlers lock `GIC` (`interrupts/mod.rs:176`) and `SCHEDULER` (`arch/aarch64/mod.rs:105` three separate times!). Furthermore, syscall paths nest `SCHEDULER.lock()` -> `ENDPOINT_REGISTRY.lock()` -> `FRAME_ALLOCATOR` / `SLAB_ALLOCATOR` without a formal lock-ordering specification (`PROCESS_MANAGER` vs `SCHEDULER` vs `ENDPOINT` vs `ALLOCATOR`). Mechanical conversion of all locks to `lock_irqsave()` without analyzing nesting risks AB-BA deadlocks and excessive interrupt-off latency.
4. **Trigger Conditions:** Timer/SPI IRQ preempting a core while an IRQ-shared lock is held via `.lock()`, or inverted multi-lock acquisition under SMP/interrupts.
5. **Consequences:** Single-core self-deadlock (`APCS` WDT reset / infinite hang) or AB-BA multi-core hang.
6. **Severity:** **Critical**.
7. **Affected Platforms:** Both (`qemu`, `hanoip`).
8. **Dependencies:** **`M1-C`**; blocks real device SPIs (`M7-A`) and multi-core SMP (`M6`).
9. **Corrective Approach:** Audit every static lock for IRQ sharing vs process-only context; formalize the global lock-ordering DAG in `M1-C`; convert strictly IRQ-shared locks (`GIC`, `SCHEDULER`/`PerCpuRunqueue`, `FRAME_ALLOCATOR`, `SLAB_ALLOCATOR`, `UX_INPUT_QUEUE`, `ENDPOINT_REGISTRY`, `NOTIFICATION_REGISTRY`) to typed `IrqSpinlock<T>` with debug-mode lock-rank verification; consolidate `handle_lower_el_irq` to a single lock acquisition.
10. **Regression Tests:** Runtime `DAIF.I == 1` + lock-rank verifier under simulated IRQ storms (`10,000` ticks).

---

### DEF-P0-03 — `HeapAllocatorInner::alloc` Ignores Alignment & Non-Growable `1 MiB` Arena
1. **File & Symbol:** `kernel/src/mm/heap.rs` (`HeapAllocatorInner::alloc`, `dealloc`), `kernel/src/mm/mod.rs` (`DEFAULT_HEAP_SIZE`, `init_heap`).
2. **Lines:** `heap.rs:8, 79-115, 120-160`; `mm/mod.rs:308-336`.
3. **Technical Explanation:** `let _align = layout.align().max(16);` (`heap.rs:80`) computes alignment and immediately discards it, aligning payloads to at most 16 bytes; `DEFAULT_HEAP_SIZE = 1 MiB` (`64 x 16 KiB` contiguous frames) cannot expand after boot.
4. **Trigger Conditions:** Allocations with `align > 16` (`32/64/4096 B`) or kernel heap live usage exceeding `1 MiB`.
5. **Consequences:** Misaligned pointer UB/faults or early `OutOfMemory` aborts despite gigabytes of free DRAM.
6. **Severity:** **Critical**.
7. **Affected Platforms:** Both.
8. **Dependencies:** **`M2`**.
9. **Corrective Approach:** Split oversized-alignment free blocks cleanly with recorded header back-offset (`dealloc` recovers exact `BlockHeader`), and expand heap dynamically using discontiguous `16 KiB` chunks mapped into `TTBR1` from bootstrap/zone frame allocators (bounded by kernel heap policy ceiling).
10. **Regression Tests:** Align `16..16384 B` allocation/free fuzz + multi-chunk growth past `1.5 MiB`.

---

### DEF-P0-04 — Capability Generation-`0` Forgery & Stale `CapFastCache`
1. **File & Symbol:** `kernel/src/capability/table.rs` (`CapTable::get`, `get_mut`, `revoke_with_objects`), `kernel/src/ipc/endpoint.rs` (`CapFastCache`).
2. **Lines:** `capability/table.rs:131-162, 312-324`; `ipc/endpoint.rs:16-70`.
3. **Technical Explanation:** `if gen != 0 && self.generations[idx] != gen` (`table.rs:137, 154, 322`) exempts `gen == 0` handles from generation checks; `CapFastCache` tracks no revocation epoch.
4. **Trigger Conditions:** Passing `slot_idx | (0 << 16)` after slot revoke/reuse; caching handles across revocations.
5. **Consequences:** Full anti-ABA privilege bypass / capability forgery.
6. **Severity:** **Critical**.
7. **Affected Platforms:** QEMU (active), `hanoip` (`M5+`).
8. **Dependencies:** **`M4-A`** (`gen != 0`), **`M4-B`** (`CapFastCache` epoch + CDT sync).
9. **Corrective Approach:** Reject `gen == 0` in `get`/`get_mut`/`revoke`; add monotonic `revocation_epoch: AtomicU64` to `CapTable` verified on every `CapFastCache` lookup (`ADR-R04`).
10. **Regression Tests:** Red-team test invoking `gen = 0` & revoked cached handles -> must fail with `EBADF`.

---

### DEF-P0-05 — Direct EL1 User-Pointer Dereference & Unchecked `SYS_SHM_MAP`
1. **File & Symbol:** `kernel/src/syscall/mod.rs` (`SYS_WAITPID`, `SYS_TOUCH_POLL`, `SYS_TIME_GET`, `SYS_SHM_MAP`, `SYS_WRITE`).
2. **Lines:** `syscall/mod.rs:336, 583-587, 675-677, 681-746, 768-771`.
3. **Technical Explanation:** Several syscalls dereference raw EL0 pointers (`out_ptr as *mut T`, user slice cast in `SYS_WRITE`) instead of using safe `PHYS_DIRECT_MAP` per-page copies; `SYS_SHM_MAP` omits checked address overflow, physical allowlist validation, frame refcounts, and unmap tracking (`SYS_SHM_UNMAP` absent).
4. **Trigger Conditions:** Enabling `PAN`, concurrent SMP unmaps, unmapped/kernel-VA arguments, overflowing `MemoryRegion`.
5. **Consequences:** EL1 aborts, privilege escalation, page-table leaks, quota bypass.
6. **Severity:** **Critical**.
7. **Affected Platforms:** QEMU (active), `hanoip` (`M5+`).
8. **Dependencies:** **`M4-A`** (`copy_from_user`/`copy_to_user`, bounds), **`M4-B`** (`ShmObject` + `SYS_SHM_UNMAP` + CDT unmap on revoke).
9. **Corrective Approach:** Centralize `copy_from_user` / `copy_to_user` via `AddressSpace::translate` -> `phys_to_kernel_ptr`; validate `MemoryRegion` via `checked_add`, allowed pool class, quota, and refcount tracking.
10. **Regression Tests:** Adversarial user-pointer fault matrix (`0xFFFF_...`, NULL zone, RO page, page-boundary span, `MemoryRegion` wrap).

---

### DEF-P0-06 — `INDBIN` Unchecked Integer Overflow & Missing Authenticity Verification
1. **File & Symbol:** `kernel/src/loader/indbin.rs` (`IndbinHeader`, `parse_header`, `load_indbin`).
2. **Lines:** `loader/indbin.rs:22-35, 81-112`.
3. **Technical Explanation:** Unchecked `u64` additions (`lines 81, 87, 97, 101`) trigger release-mode panics (`Cargo.toml` enables `overflow-checks = true`); `stack_size` is unbounded; `header.checksum` (`line 34`) is unchecked; and the loader has **zero cryptographic signature, manifest permission verification, key trust, revocation, or rollback protection** (so adding only a checksum would verify corruption but still permit arbitrary forged apps in `SYS_SPAWN`).
4. **Trigger Conditions:** Crafted `.indbin` header (`overflow-checks` panic) or untrusted external app load.
5. **Consequences:** Immediate kernel DoS/panic (`M2`) or arbitrary malicious app execution (`M8-B`).
6. **Severity:** **High**.
7. **Affected Platforms:** Both.
8. **Dependencies:** **`M2`** (`checked_add`, alignment, partial-map cleanup, integrity digest for built-in images) + **`M8-B`** (`ADR-R08` Ed25519 manifest + CRL + anti-rollback before external `SYS_SPAWN`).
9. **Corrective Approach:** Fix arithmetic/alignment/cleanup & digest in `M2`; require full cryptographic signature, signed permission manifest, trusted root key, CRL, and monotonic version anti-rollback in `M8-B` before executing any external/downloaded binary.
10. **Regression Tests:** Overflow/truncation fuzz tests (`M2`) + forged-signature, bad-manifest, revoked-key, & downgrade tests (`M8-B`).

---

### DEF-P0-07 — `ASID_ALLOCATOR` Bypass (`pid as u16`) & Unsafe ASID Rollover
1. **File & Symbol:** `kernel/src/task/manager.rs`, `kernel/src/task/process.rs`, `kernel/src/mm/asid.rs`.
2. **Lines:** `task/manager.rs:208-212`; `task/process.rs:89-91`; `mm/asid.rs:77-95, 118-131`.
3. **Technical Explanation:** `spawn_process_configured` sets `let asid = pid as u16`, bypassing `ASID_ALLOCATOR`; PID `256`/`65536` aliases/fails; `trigger_rollover` bumps `generation` without clearing dead bitmap bits or coordinating remote CPU `TLBI` acks before ASID reuse.
4. **Trigger Conditions:** Spawning >`255` processes (8-bit ASID) or >`65535` processes, or reusing rolled-over ASIDs on SMP.
5. **Consequences:** Cross-process stale TLB aliases or permanent process spawn denial.
6. **Severity:** **Critical**.
7. **Affected Platforms:** QEMU (active), `hanoip` (`M5+`).
8. **Dependencies:** **`M3`**, **`M6`** (remote CPU ack coordination via IPI **without** holding scheduler/allocator spinlocks during ack waits).
9. **Corrective Approach:** Route all allocations through `ASID_ALLOCATOR` storing `(asid, generation)` per `AddressSpace`; on rollover, snapshot live CPU ASIDs, broadcast `TLBI VMALLE1IS` / await remote acks lock-free, increment generation, clear dead bits, and release ASIDs strictly via retirement protocol (`ADR-R09`).
10. **Regression Tests:** `>350` spawn/exit rollover soak under 8-bit cap + cross-core ASID isolation test (`M6`).

---

### DEF-P0-08 — Unsafe `AddressSpace` Lifecycle, Free-Before-TLBI, Kernel in `TTBR0`, & Unmasked `tlbi`
1. **File & Symbol:** `kernel/src/mm/address_space.rs`, `kernel/src/mm/page_table.rs`.
2. **Lines:** `address_space.rs:84-88, 163-176, 213-229`; `page_table.rs:904-915, 1288-1304, 1361-1375, 1497-1509`.
3. **Technical Explanation:**
   - **(a)** `unmap_user` (`172`) frees `phys` before `unmap_page_4k_asid` (`174`).
   - **(b)** `AddressSpace` has no `Drop` / retirement guard; however, an unconditional `Drop` that frees page tables while `TTBR0_EL1` still points to that space on the local or a remote core would cause immediate translation-walk UAF!
   - **(c)** `tlbi vaae1is` sites omit the 44-bit VA mask `& 0x0000_0FFF_FFFF_FFFF`, corrupting `[51:44]` (`TTL`/`RES0`) for `TTBR1` `0xFFFF_...` VAs (`page_table.rs:1627-1650` confirms `T0SZ=16, T1SZ=16` = 48-bit VA).
   - **(d)** Kernel text/heap unnecessarily mapped into user `TTBR0` (`address_space.rs:84-88`).
4. **Trigger Conditions:** Process exit / failed `load_indbin` / higher-half `TTBR1` page unmap.
5. **Consequences:** Frame/table UAF, stale kernel TLBs, memory leaks.
6. **Severity:** **Critical**.
7. **Affected Platforms:** Both (`tlbi` Core 0; `AddressSpace` EL0).
8. **Dependencies:** **`M2`** (`tlbi` mask, unmap-before-free, kernel removal from `TTBR0`, single-core retirement) + **`M3`/`M6`** (`active_cpu_mask` + remote TLB ack + `REAP_QUEUE` deferred freeing).
9. **Corrective Approach:** Implement central `mm/tlb.rs` (`ADR-R09`) with exact `& 0x0000_0FFF_FFFF_FFFF` mask (`[43:0]`), active-CPU mask tracking, mandatory switch-away + local/remote TLBI ack **before** frame reclamation or ASID release, and deferred `REAP_QUEUE` if `active_cpu_mask != 0` at drop.
10. **Regression Tests:** Failed `load_indbin` zero-leak check, intentional active-ASID switch-away before `destroy()` assertion, masked `tlbi` encoding test, `0` kernel VAs in `TTBR0`.

---

### DEF-P0-09 — Incomplete & Unreachable Copy-on-Write (`handle_cow_fault_4k`)
1. **File & Symbol:** `kernel/src/mm/page_table.rs`, `kernel/src/mm/address_space.rs`, `kernel/src/arch/aarch64/mod.rs`.
2. **Lines:** `page_table.rs:1431-1458`; `address_space.rs:202-204`; `arch/aarch64/mod.rs:73-97`.
3. **Technical Explanation:** `handle_cow_fault_4k` calls `map_page_4k` on a live PTE (violating BBM & omitting TLBI), ignores `allocated_frames`, has no physical frame refcounting, and `handle_lower_el_sync` kills all non-SVC EL0 faults with `-11`.
4. **Severity:** **High**.
5. **Dependencies:** **`M3`** (requires bootstrap allocator + 4 KiB subframe refcounts + `ADR-R09` TLB helper first).
6. **Corrective Approach:** `dec_ref` / `inc_ref` per 4 KiB frame; fast upgrade when `refcount == 1` via BBM `change_permission_4k`, else copy to new frame + BBM `remap_page_4k(..., asid)` + `dec_ref(old)`; wire `EC=0x24` permission faults in `handle_lower_el_sync`.
7. **Regression Tests:** Multi-process CoW write isolation + double-free exit check.

---

### DEF-P0-10 — Incomplete Page-Table Teardown
1. **File & Symbol:** `kernel/src/mm/page_table.rs` (`PageTableManager4K::teardown`, `PageTableManager16K`).
2. **Lines:** `page_table.rs:995-1029`.
3. **Technical Explanation:** `PageTableManager4K::teardown` ignores `is_block()` (`2 MiB`/`1 GiB`) entries; `PageTableManager16K` has no `teardown`.
4. **Severity:** **Medium**.
5. **Dependencies:** **`M2`** / **`M3`**.
6. **Corrective Approach:** Walk/clear `is_block()` leaves with refcount accounting in 4K teardown and add `PageTableManager16K::teardown` for dynamic non-boot regions.
7. **Regression Tests:** Mixed 4K + 2M map/teardown leak == `0`.

---

### DEF-P0-11 — Memory Ceilings (`256 MiB` RAM, `1 MiB` Slab Bucket) & Dead `OOM_KILLER`
1. **File & Symbol:** `kernel/src/mm/layout.rs`, `frame.rs`, `slab.rs`, `mod.rs`.
2. **Lines:** `layout.rs:34, 39`; `frame.rs:5-6`; `slab.rs:14, 150-152, 189`; `mm/mod.rs:114-115`.
3. **Technical Explanation:** Static `MAX_MANAGED_DRAM_WINDOW_BYTES = 256 MiB`, static `1 GiB` bitmap (`frame.rs`), `MAX_SLAB_FRAMES = 64` (`1 MiB` = max `256` x 4 KiB user pages OS-wide), and retained last slab page limit memory severely despite 6 GiB DRAM; `OOM_KILLER`/`PRESSURE_MANAGER` are test-only.
4. **Severity:** **High**.
5. **Dependencies:** **`M3`** (requires two-stage **bootstrap physical allocator** before carving dynamic multi-zone bitmaps & refcount tables across DTB banks, distinguishing Nominal vs DTB vs Reserved vs No-Map vs Kernel vs Allocatable memory).
6. **Corrective Approach:** Add early bump bootstrap allocator inside validated low bank -> carve zone bitmaps & `u16` per-4K refcount arrays -> separate unlimited 4 KiB subframe pool from small-object slab -> wire pressure/OOM callbacks.
7. **Regression Tests:** Exact 6-way DTB memory classification unit test (e.g., SM7150 holes) + `>4096` 4K allocations + OOM determinism.

---

### DEF-P0-12 — Early DTB Deref Hazard & Unrecorded Hardware Exception Panics
1. **File & Symbol:** `kernel/src/arch/aarch64/boot.s`, `kernel/src/panic.rs`, `kernel/src/hal/platform/ramoops.rs`.
2. **Lines:** `boot.s:140-152, 165-166`; `panic.rs:253-289`.
3. **Technical Explanation:** `boot.s:144` `ldr w1, [x0]` dereferences bootloader `x0` without alignment/range check; `.Ldtb_corrupted_panic` (`165`) unused; `panic_exception` omits `ramoops::record_panic`, `dc cvac` flush, `DAIF` mask, and SMP halt.
4. **Severity:** **High**.
5. **Dependencies:** **`M1-B`**.
6. **Corrective Approach:** Validate `x0` alignment & DRAM bounds before `ldr w1, [x0]`; mask `DAIF` on panic entry; record full `ExceptionContext` to `ramoops` + clean cache; halt peers if SMP active.
7. **Regression Tests:** Bad-DTB `x0` test + `panic_exception` -> `ramoops` persistence verify.

---

### DEF-P0-13 — Physical-Device (`hanoip`) OS Runtime & EL0 Completely Bypassed
1. **File & Symbol:** `kernel/src/main.rs`, `kernel/src/userspace/runtime.rs`, `Makefile`.
2. **Lines:** `main.rs:161-216, 236-248`; `Makefile:17-31`.
3. **Technical Explanation:** `main.rs:215` calls `run_interactive_display_loop() -> !`, bypassing `SCHEDULER` and EL0 `.indbin` execution on `hanoip`.
4. **Severity:** **Critical**.
5. **Dependencies:** **`M5`** (strictly gated on `M0`–`M4-A`).
6. **Corrective Approach:** Embed signed built-in `initd`/`devmgr`/`logd`/`uxd` in `kernel-hanoip` and transfer control from hardware init into Core-0 `enter_runtime()`.
7. **Regression Tests:** Physical Moto G60 Core-0 EL0 boot + child fault survival (`HW-G2`).

---

### DEF-P0-14 — Simulated SMP (`MAX_CPUS=4`, No DTB PSCI), Array-Only IPIs & `static mut KERNEL_SAVED_CONTEXT`
1. **File & Symbol:** `kernel/src/smp/core.rs`, `kernel/src/smp/ipi.rs`, `kernel/src/task/mod.rs`, `kernel/src/arch/aarch64/boot.s`.
2. **Lines:** `smp/core.rs:8, 73-91`; `smp/ipi.rs:45-78`; `task/mod.rs:23`.
3. **Technical Explanation:** Fake state-flip `bringup_secondary`, hardcoded `MAX_CPUS=4`, software `[Option<IpiMessage>; 4]` mailboxes without `ICC_SGI1R_EL1`, global `static mut KERNEL_SAVED_CONTEXT`, and no DTB `/psci` conduit reader (`hvc` vs `smc` is inferred/hardcoded rather than read from DTB).
4. **Severity:** **Critical**.
5. **Dependencies:** **`M6`** (gated strictly on `M1-C`, `M1-D`, `M1-E`, `M5`, and `TPIDR_EL1` PerCpu).
6. **Corrective Approach:** `TPIDR_EL1` `[PerCpu; 8]`, DTB `/psci` `method` parsing, secondary asm init (`GICR`+`VBAR`+`TTBR1`), `ICC_SGI1R_EL1` hardware SGIs, staged `0 -> 2 -> 4 -> 8` core activation.
7. **Regression Tests:** QEMU `-M virt,gic-version=3 -smp 4` + Moto G60 `2 -> 4 -> 8` core soak (`HW-G3`).

---

### DEF-P0-15 — Security Spine, Cross-Process CDT & `driver_framework` Disconnected
1. **File & Symbol:** `kernel/src/syscall/mod.rs`, `kernel/src/audit/log.rs`, `kernel/src/capability/table.rs`, `kernel/src/driver_framework/*`.
2. **Lines:** `audit/log.rs:10, 62`; `capability/table.rs:352-354`; `syscall/mod.rs:1-962`.
3. **Technical Explanation:** `POLICY_ENGINE`, `AUDIT_LOG`, `CONSENT_BROKER`, and `DEVICE_MANAGER`/`DMA_BROKER`/`IRQ_BROKER` are absent from `syscall/`; `AuditLog` stops cleanly at `128` entries with no persistent rotation/recovery; cross-process CDT revocation does not cascade; DMA/MMIO hardware isolation rules remain unbacked by SMMU (`M9-A`).
4. **Severity:** **Critical**.
5. **Dependencies:** **`M4-A`** (`CapTable` checks) + **`M4-B`** (CDT + Policy/Audit ring + persistent anchor) + **`M7-A/B`** (`driver_framework`).
6. **Corrective Approach:** Wire `ADR-R03` & `ADR-R04` (`PolicyEngine` gate, CDT recursive revocation + SHM unmap, `AuditLog` checkpoints, keep DMA in trusted EL1/bounded pools until SMMU verified).
7. **Regression Tests:** Cross-process revoke + SHM access fault + >256-event audit checkpoint recovery + red-team security suite.

---

### DEF-P0-16 — Last-Blocked Task Suicide (`-11`), 1-Waiter Endpoints & Stubbed Syscalls
1. **File & Symbol:** `kernel/src/syscall/mod.rs`, `kernel/src/task/scheduler.rs`, `kernel/src/ipc/endpoint.rs`.
2. **Lines:** `syscall/mod.rs:477-485, 544-599`; `scheduler.rs:162-186`; `ipc/endpoint.rs:103-113`.
3. **Technical Explanation:** `block_current_and_schedule` returns `false` when all tasks block -> `terminate_current_process(-11)` kills daemon runtime; 1-waiter endpoints return `EBUSY`; `SYS_IPC_CALL`, `SYS_SPAWN`, and blocking `SYS_WAITPID` are stubs.
4. **Severity:** **High**.
5. **Dependencies:** **`M4-A`** (`Idle` task `wfi` + child containment) & **`M4-B`** (complete `IND_OS_IPC_ABI_SPECIFICATION.md` ABI).
6. **Corrective Approach:** Per-CPU `Idle` (`wfi`), bounded FIFO endpoint wait queues, one-shot `ReplyCap` (`CALL`/`REPLY`), `SYS_NOTIFY_*`.
7. **Regression Tests:** Idle `wfi` wakeup test (`M4-A`) + 3-client concurrent RPC stress (`M4-B`).

---

### DEF-P0-17 — Broken `services::telephony` Call Lifecycle (`Dialing` Hangup vs Mute Ambiguity)
1. **File & Symbol:** `kernel/src/services/telephony.rs` (`dial_call`, `end_active_call`, `toggle_mute`, test line `347`).
2. **Lines:** `services/telephony.rs:288, 304, 321, 342-350`.
3. **Technical Explanation:** `dial_call()` sets `CallPhase::Dialing`, yet `end_active_call()` (`304`) and `toggle_mute()` (`321`) reject `!is_in_call()`, breaking `telephony_validates_digits_and_tracks_call_lifecycle_when_ready` (`86/87` fail on `toggle_mute()` at `347`). Product semantics for **Hangup during `Dialing`** (ALWAYS valid — users cancel ringing/outgoing calls) vs **Mute during `Dialing`** (either intentionally permitted/queued once active, or rejected cleanly with distinct state contract rather than silently conflated) were left unspecified in the implementation.
4. **Severity:** **High** (actively failing CI).
5. **Dependencies:** **`M0-B`**.
6. **Corrective Approach:** Explicitly define `can_hangup()` (`Dialing | Active | Held`) distinct from `can_mute()` (verify whether RIL/QMI spec pre-stages mute cleanly across `Dialing -> Active` or constrains mute strictly to `Active` while updating the call-lifecycle test accordingly without masking real bugs).
7. **Regression Tests:** Separate `dialing_hangup_succeeds` and explicit `mute_during_dialing_and_active` tests (`87/87` `services_host_test`).

---

### DEF-P0-18 — Unverified EL2/EL3 `ICC_SRE_EL2` Accessibility & Kryo 470 Silver Erratum `2441007` Status
1. **File & Symbol:** `kernel/src/arch/aarch64/boot.s`, `kernel/src/arch/aarch64/errata.rs`, `kernel/src/mm/mmu_tests.rs`.
2. **Lines:** `boot.s:48-54`; `errata.rs:20-55`; `mmu_tests.rs:93-98`.
3. **Technical Explanation:** `boot.s` only reads `ICC_SRE_EL2` into `x21` without inspecting `EL3`/`SCR_EL3.NS`/`ICC_SRE_EL3` trap behavior or writing `SRE | Enable` (`bit 0 | bit 3`) with readback verification. Meanwhile, `errata.rs:24-27` explicitly keeps ARM Cortex-A55 erratum `2441007` **`false`** for Qualcomm Kryo 470 Silver (`implementer 0x51, part 0x805`) due to lacking Qualcomm vendor silicon errata confirmation (while enabling `1286807` on Kryo 470 Gold `0x51/0x804`).
4. **Severity:** **High**.
5. **Dependencies:** **`M1-D`** (`GIC` SRE hardware readback) & **`M1-E`** (hardware `MIDR_EL1`/`REVIDR_EL1`/`AIDR_EL1` identification + vendor errata decision).
6. **Corrective Approach:** Probe EL2 presence cleanly, set `ICC_SRE_EL2 |= (1 << 0) | (1 << 3)` safely with fault tolerance & readback log (and probe `ICC_SRE_EL1.SRE` readback after dropping to EL1); capture actual `MIDR_EL1`/`REVIDR_EL1` of all `6x Silver + 2x Gold` cores on `ZD2225QGHM` before deciding conservative vs targeted `2441007` workaround.
7. **Regression Tests:** Boot EL2/EL1 `ICC_SRE_*` readback assertion + `errata.rs` `MIDR`/`REVIDR` matrix tests.

---

### DEF-P0-19 — Polled Devices, Single-Touch UI Drop, Unconfirmed Panel Refresh Mode & Dual-UI/Dead Crates
1. **File & Symbol:** `kernel/src/hal/platform/hanoip_display/event_loop.rs`, `display_panel.rs`, `ilitek_tddi.rs`, `ufs_hanoip.rs`, `usb_dwc3.rs`, `kernel/src/ui/*`, `userspace/{ux,ais,net,store,shell,edit}/src/main.rs`.
2. **Lines:** `event_loop.rs:255-285`; `display_panel.rs:419-518, 576-579`; `ilitek_tddi.rs:65`; `userspace/{ais,net,store,shell,edit}/src/main.rs`.
3. **Technical Explanation:** Polled SPI/UFS/DWC3 drains battery (0% `WFI` at idle); `KernelTouchPoint` drops multi-touch fingers; `display_panel.rs` targets `120 Hz` (`579`) while actual DFPS mode (`60/90/120 Hz` at `576`) is unconfirmed on physical hardware; ~35K SLOC UI is duplicated across EL1 & EL0 while 5 userspace crates remain spin-loop stubs.
4. **Severity:** **High**.
5. **Dependencies:** **`M0-C`** (confirm hardware DFPS Hz & display/touch), **`M7-A/B`** (SPI IRQs + `WFI` + multi-touch), **`M8-A`** (single `uxd` UI).
6. **Corrective Approach:** Measure actual `detected_hw_hz` on silicon first; convert Core-0 drivers to IRQ + `Notification` + `WFI` in `M7-A`; consolidate UI cleanly into `userspace/ux` in `M8-A`.
7. **Regression Tests:** `PERF-08`/`PERF-09` gated on confirmed hardware Hz; `PERF-12` idle `WFI > 90%`; multi-touch 2-finger UI test; single `uxd` parity.

# IND OS — M1-C IRQ-Safe Synchronization & Kernel Lock-Ordering (`DEF-P0-02`)

- **Date:** `2026-12-12 06:55 IST`
- **Task:** `M1-C` — Eliminate Same-Core Interrupt Re-Entry Deadlocks & Establish Acyclic Kernel Lock Ordering
- **Baseline:** `main` @ `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`+ M0-B + M0-D + M1-A + M1-B`)
- **Images Verified:** `kernel/target/aarch64-unknown-none/debug/indk.bin` (`QEMU virt` live boot) & `target/indos-hanoip-boot.img` (`3,067,904 B`, SHA-256 `75ecc5fc41c0f6cb7c0a04af82a6e0425a8142e3381295c472d991e7ddd8f6d9`)

---

## 1. Original Deadlock & Lock-Order Mechanisms Identified

1. **Same-Core Interrupt Re-Entry on IRQ-Shared Core Locks:**
   - [`SCHEDULER`](file:///Users/dhan/IndOS/kernel/src/task/scheduler.rs), [`CONSOLE`](file:///Users/dhan/IndOS/kernel/src/console.rs), [`GIC`](file:///Users/dhan/IndOS/kernel/src/drivers/gicv2.rs), [`HEAP`](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs), [`UX_INPUT_QUEUE`](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs), [`ENDPOINT_REGISTRY`](file:///Users/dhan/IndOS/kernel/src/ipc/mod.rs), and `PageTableManager` allocator paths used bare `.lock()` rather than `.lock_irqsave()`. An interrupt arriving while EL1 held any of these locks on the same CPU would re-enter `.lock()` (e.g., via `handle_irq_dispatch` -> `GIC`, or logging/scheduling/heap) and spin forever.
2. **Repeated Scheduler Lock Acquisitions & In-Lock Logging:**
   - [`handle_lower_el_irq`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs#L116-L125) acquired `SCHEDULER.lock()` three separate times (`on_timer_tick`, `current_process`, `schedule_next`) and called `log_info!` between acquisitions. `handle_lower_el_sync` acquired `SCHEDULER.lock()` twice before calling `handle_user_fault`.
3. **Genuine Lock-Order Inversions Caught by Rank Tracking (and Confirmed in Live QEMU Boot):**
   - **`CONSOLE` vs `SCHEDULER` Inversion:** `Scheduler` methods called `log_info!` (`CONSOLE`) while holding `SCHEDULER`, whereas Stage 32 in [`kernel/src/verification.rs`](file:///Users/dhan/IndOS/kernel/src/verification.rs) previously acquired `CONSOLE` before `FRAME_ALLOCATOR` and `SCHEDULER`.
   - **`HARDWARE_INVENTORY` vs `FRAME_ALLOCATOR` Inversion (Caught Live on First QEMU Boot):** `mm::init_memory_with_bounds()` held `HARDWARE_INVENTORY` across `FRAME_ALLOCATOR.lock_irqsave()` while Stage 07 held `FRAME_ALLOCATOR` across `HARDWARE_INVENTORY.lock()`.
4. **GICv2 Unexpected Level-IRQ Storm Risk & Non-Atomic `disable_interrupts_save()`:**
   - [`handle_irq_dispatch`](file:///Users/dhan/IndOS/kernel/src/interrupts/mod.rs#L138-L200) masked unexpected IRQs before EOI on `hanoip` GICv3 but called only `end_of_interrupt(irq)` without disabling the line on GICv2; `disable_interrupts_save()` executed two separate `asm!` statements instead of one non-reorderable `asm!` block.

---

## 2. Complete Kernel Lock Inventory & IRQ-Shared Classification

| Lock Symbol | File | `LockRank` | IRQ-Shared | Execution Contexts | Nesting Permitted | SMP Ready |
| :--- | :--- | :--- | :---: | :--- | :--- | :--- |
| `SCHEDULER` | `task/scheduler.rs` | `Scheduler (1)` | **Yes** | Lower-EL IRQ, fault, syscalls, runtime | Acquires `ProcessManager`, `EndpointRegistry`, `Slab`, `Frame`, `Console`, `Heap` | Needs per-CPU runqueues (M6) |
| `PROCESS_MANAGER` | `task/manager.rs` | `ProcessManager (2)` | **Yes** | `Scheduler::exit_current`, syscalls, spawn/reap | Acquires `NamespaceRegistry`, `ObjectTable`, `Slab`, `Asid`, `Console`, `Heap` | Single global table |
| `CURRENT_PROCESS` | `task/mod.rs` | `CurrentProcess (3)` | **Yes** | SP-11 legacy runner & syscall fallback | Leaf under current use | Legacy SP-11 |
| `IRQ_BROKER` | `driver_framework/mod.rs` | `IrqBroker (4)` | **Yes** | Future IRQ delivery & syscall ack | May signal `NotificationRegistry` / `EndpointRegistry` | Single table |
| `NOTIFICATION_REGISTRY` | `ipc/mod.rs` | `NotificationRegistry (5)` | **Yes** | Syscalls, IRQ signaling, verification | May precede `EndpointRegistry` | Single table |
| `ENDPOINT_REGISTRY` | `ipc/mod.rs` | `EndpointRegistry (6)` | **Yes** | Syscalls (`SCHEDULER` held), verification | Leaf relative to `SCHEDULER`/`NOTIFICATION_REGISTRY` | Single table |
| `NAMESPACE_REGISTRY` | `capability/mod.rs` | `NamespaceRegistry (7)` | **Yes** | Process spawn/reap (`PROCESS_MANAGER` held) | Acquires `ObjectTable` | Single table |
| `OBJECT_TABLE` | `object/mod.rs` | `ObjectTable (8)` | **Yes** | Spawn/reap, verification | Leaf relative to `NAMESPACE_REGISTRY` | Single table |
| `CONSENT_BROKER`, `POLICY_ENGINE`, `AUDIT_LOG` | `consent/`, `policy/`, `audit/` | `9..11` (`ui_bridge.rs` uses `lock_irqsave`) | Partial | Syscalls, UI security spine | `ConsentBroker < PolicyEngine < AuditLog` | Single tables |
| `SLAB_ALLOCATOR` | `mm/slab.rs` | `SlabAllocator (12)` | **Yes** | 4K page-table alloc/CoW/teardown (`SCHEDULER`/`PROCESS_MANAGER` held) | Acquires `FrameAllocator` | Single table |
| `FRAME_ALLOCATOR` | `mm/mod.rs` | `FrameAllocator (13)` | **Yes** | Page tables, DMA alloc, `SLAB_ALLOCATOR` refill | May read `HardwareInventory`; never `SLAB_ALLOCATOR` | Single bitmap |
| `ASID_ALLOCATOR` | `mm/asid.rs` | `AsidAllocator (14)` | **Yes** | Address-space create/destroy (`PROCESS_MANAGER` held) | Leaf | Needs remote TLB ACK in M6 |
| `HARDWARE_INVENTORY` | `mm/mod.rs` | `HardwareInventory (15)` | No | Boot memory discovery, frame audit | Leaf | Boot-mostly |
| `GIC` / `GICV3_REPORT` | `drivers/gicv2.rs`, `gicv3.rs` | `Gic (16)` | **Yes** | `handle_irq_dispatch`, GIC init/probe | Pure MMIO leaf (dropped before timer/SPI handlers) | GICD shared, GICR per-CPU |
| `UX_INPUT_QUEUE` | `syscall/mod.rs` | `InputQueue (17)` | **Yes** | Touch/input push & `SYS_TOUCH_POLL` | Leaf | Bounded ring |
| `RAMOOPS` | `hal/platform/ramoops.rs` | Unranked / `try_lock` | Yes (`try_lock`) | Logger sink, panic handler | Preserved untouched (`M1-B`) | Contention drops safely |
| `CONSOLE` | `console.rs` | `Console (19)` | **Yes** | `_print` / `println!` / `log_*!` | Leaf lock (no other locks inside) | Global UART |
| `HEAP` (`LockedHeap`) | `mm/heap.rs` | `Heap (20)` | **Yes** | `GlobalAlloc` (`Box`/`Vec`) from any rank `< 20` | Pure intrusive free-list leaf | Global arena |
| Peripheral / driver locks (`VFS`, `HANOIP_RESOURCES`, service locks, etc.) | `drivers/`, `hal/`, `services/` | `Unranked (0)` | Context-dependent | Normal thread / HAL init | Untouched drivers remain `Unranked` unless IRQ-shared | Outside M1-C scope |

---

## 3. Synchronization Architecture & DAIF Save/Restore Semantics

1. **`disable_interrupts_save()` ([`kernel/src/interrupts/mod.rs`](file:///Users/dhan/IndOS/kernel/src/interrupts/mod.rs#L54-L69)):** Executes `mrs {}, daif` + `msr daifset, #2` + `isb` in a single non-reorderable inline assembly block, capturing the pre-entry `DAIF` register while masking `DAIF.I` (bit 7).
2. **`restore_interrupts(prev_daif)`:** Unmasks `DAIF.I` via `enable_interrupts()` (`msr daifclr, #2; isb`) **only** when `(prev_daif & (1 << 7)) == 0` (and on `hanoip`, only once `gicv3::is_irq_dispatch_ready()` is true). Nested `lock_irqsave()` guards preserve prior masked state (`prev_daif & (1 << 7) != 0`), preventing premature unmasking until the outermost guard drops.
3. **`Spinlock` Rank & Contention Semantics ([`kernel/src/sync/spinlock.rs`](file:///Users/dhan/IndOS/kernel/src/sync/spinlock.rs)):**
   - Added `LockRank` (1..=20 + `Unranked = 0`), lockless per-CPU `HELD_RANKS[cpu]: AtomicU64` bitmask (`check_and_push_rank` BEFORE spinning so recursive/inverted acquires trip immediately rather than deadlocking), `try_lock_irqsave()`, and `LOCK_ORDER_VIOLATIONS` / `IRQ_SAFETY_VIOLATIONS` counters.
   - All core guard releases store `locked = false` (`Ordering::Release`), clear their rank bit, and restore `prev_daif` via RAII `Drop`.

---

## 4. Subsystem Changes Made

- **GIC & Interrupt Dispatch ([`interrupts/mod.rs`](file:///Users/dhan/IndOS/kernel/src/interrupts/mod.rs), [`drivers/gicv2.rs`](file:///Users/dhan/IndOS/kernel/src/drivers/gicv2.rs), [`drivers/gicv3.rs`](file:///Users/dhan/IndOS/kernel/src/drivers/gicv3.rs), [`main.rs`](file:///Users/dhan/IndOS/kernel/src/main.rs), [`hal/platform/hanoip.rs`](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip.rs)):**
  - Upgraded `GIC` and `GICV3_REPORT` to `LockRank::Gic` (`irq_shared = true`) and converted all callers to `.lock_irqsave()`.
  - `init_interrupts()` acquires `GIC.lock_irqsave()` once for distributor/interface setup before timer enable.
  - `handle_irq_dispatch()` holds `GIC.lock_irqsave()` only across `acknowledge_irq()` and `end_of_interrupt()`, treats `irq >= 1020 || irq == SPURIOUS_IRQ` as spurious without EOI, and masks unexpected GICv2 sources (`disable_irq`) before EOI while incrementing `UNEXPECTED_INTERRUPTS`.
- **Scheduler, Process & Syscall Paths ([`arch/aarch64/mod.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs), [`task/scheduler.rs`](file:///Users/dhan/IndOS/kernel/src/task/scheduler.rs), [`task/manager.rs`](file:///Users/dhan/IndOS/kernel/src/task/manager.rs), [`task/mod.rs`](file:///Users/dhan/IndOS/kernel/src/task/mod.rs), [`syscall/mod.rs`](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs)):**
  - Ranked `SCHEDULER`, `PROCESS_MANAGER`, `CURRENT_PROCESS`, `UX_INPUT_QUEUE`, `ENDPOINT_REGISTRY`, `NOTIFICATION_REGISTRY`, `NAMESPACE_REGISTRY`, `OBJECT_TABLE`, `IRQ_BROKER`, `CONSOLE`; converted acquisitions to `.lock_irqsave()`.
  - Consolidated `handle_lower_el_irq` (3 lock acquires -> 1), `handle_lower_el_sync` fault ID capture (2 -> 1), `run_scheduler`, and `SYS_SCHED_HINT` (2 -> 1).
- **Memory Allocators & Page Tables ([`mm/slab.rs`](file:///Users/dhan/IndOS/kernel/src/mm/slab.rs), [`mm/mod.rs`](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs), [`mm/heap.rs`](file:///Users/dhan/IndOS/kernel/src/mm/heap.rs), [`mm/page_table.rs`](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs), [`mm/address_space.rs`](file:///Users/dhan/IndOS/kernel/src/mm/address_space.rs), [`mm/asid.rs`](file:///Users/dhan/IndOS/kernel/src/mm/asid.rs)):**
  - Ranked `SLAB_ALLOCATOR (12) < FRAME_ALLOCATOR (13) < ASID_ALLOCATOR (14) < HARDWARE_INVENTORY (15) < HEAP (20)`.
  - Fixed `init_memory_with_bounds()` (`mm/mod.rs`) so `HARDWARE_INVENTORY` is dropped before acquiring `FRAME_ALLOCATOR.lock_irqsave()`.
  - Converted `LockedHeap` (`GlobalAlloc`), `PageTableManager16K::alloc_16k_frame_phys()`, `PageTableManager4K::alloc_4k_table_phys()` / `free_4k_table_phys()` / `handle_cow_fault_4k()`, and `AddressSpace` unmap/destroy paths to `.lock_irqsave()`.

---

## 5. Verification Results (All Run After Final Edit)

| Suite / Check | Outcome |
| :--- | :--- |
| `tools/m1c_sync_host_test.rs --test-threads=1` | **`6 passed; 0 failed`** (`0.00s` — virtual DAIF save/restore, nested masking, early return, `try_lock_irqsave`, contention/exclusion, rank order, allocator inversion + recursive deadlock detection, simulated IRQ deferral) |
| Headless ARM64 QEMU boot (`./tools/run_qemu.sh --log /tmp/indos_m1c_qemu.log --timeout 15`) | **PASS** — booted cleanly through `STAGE:32_LOCK_DISCIPLINE_AUDIT`, `STAGE:33_GATE_G2_READY`, `STAGE:152_EL0_TESTSUITE_PASS`, `STAGE:155_EL0_MULTI_DAEMON_IPC_PASS` (`switches=31 preempts=12 yields=7`, `0` panics, `0` rank violations) |
| `tools/exception_context_host_test.rs --test-threads=1` (`M1-A`) | **`8 passed; 0 failed`** (`0.01s`) |
| `tools/m1b_panic_ramoops_test.rs --test-threads=1` (`M1-B`) | **`6 passed; 0 failed`** (`0.01s`) |
| `tools/diagnostics_host_test.rs --test-threads=1` (`M0-D`) | **`13 passed; 0 failed`** (`0.01s`) |
| `tools/services_host_test.rs --test-threads=1` (`M0-B`) | **`88 passed; 0 failed`** (`0.08s`) |
| `tools/security_spine_ui_test.rs --test-threads=1` | **`61 passed; 0 failed`** (`0.59s`) |
| `make check` (`indk`, `hanoip_hw`, `devmgr`, `testsuite`) | **PASS** |
| `make perf-check` | **PASS** (`3 passed; 0 failed` `perf_budget::tests` + `userspace/ux`) |
| `python3 ci/verify_dual_granule.py` | **PASS** (`QEMU` + `hanoip` builds verified) |
| `make kernel-hanoip` | **PASS** (`target/indos-hanoip-boot.img`, `3,067,904 B`, SHA-256 `75ecc5fc41c0f6cb7c0a04af82a6e0425a8142e3381295c472d991e7ddd8f6d9`) |
| Moto G60 (`ZD2225QGHM`) physical hardware validation | **UNVERIFIED / UNAVAILABLE** (device disconnected) |

---

## 6. Remaining Lock Hazards & SMP-Readiness Limitations

1. **Untouched Peripheral Call Sites Outside M1-C Scope:** `ufs_hanoip.rs` and `hanoip_display/snapshot.rs` (kept untouched per M1-C boundary) still call `FRAME_ALLOCATOR.lock()`. If invoked on `hanoip` after `DAIF.I` unmasking (`SP-71D`), they rely on `IRQ_SAFETY_VIOLATIONS` tracking until converted under a display/UFS pass.
2. **Global Coarse Locks & Per-CPU Slot Zero:** `HELD_RANKS` currently indexes CPU slot `0` and `SCHEDULER`, `FRAME_ALLOCATOR`, and `SLAB_ALLOCATOR` remain global spinlocks. Enabling secondary cores in `M6` requires wiring `current_cpu_slot()` to `TPIDR_EL1`/`MPIDR_EL1`, converting per-CPU runqueues (`PER_CPU_QUEUES`), and implementing remote TLB shootdown acknowledgement protocols without holding global allocator locks.
3. **Physical Silicon `GICv3` / Hardware Preemption Timing:** Live GICv3/interrupt-storm behavior on Moto G60 (`hanoip`) remains **UNVERIFIED** pending physical device testing (`M1-D` + hardware test).

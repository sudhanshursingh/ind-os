# IND OS — System Call & IPC ABI Specification (`M4-A` / `M4-B`)

- **Baseline Date:** `2026-12-12`
- **Git Commit:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`81d3e05`)
- **Ground Truth Sources:** [`kernel/src/syscall/mod.rs`](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs), [`kernel/src/ipc/endpoint.rs`](file:///Users/dhan/IndOS/kernel/src/ipc/endpoint.rs), [`kernel/src/ipc/notification.rs`](file:///Users/dhan/IndOS/kernel/src/ipc/notification.rs), [`kernel/src/capability/table.rs`](file:///Users/dhan/IndOS/kernel/src/capability/table.rs), [`kernel/src/arch/aarch64/user_trap.s`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/user_trap.s), [`userspace/libindus/src/el0_abi.rs`](file:///Users/dhan/IndOS/userspace/libindus/src/el0_abi.rs)

---

## 1. AArch64 Trap & Register Calling Convention

User processes invoke kernel services via `svc #0` from AArch64 EL0 (`common_lower_el_sync_entry` in `user_trap.s`).

| Register | Entry Role (EL0 → EL1) | Return Role (EL1 → EL0) | Clobber / Preservation Contract |
| :--- | :--- | :--- | :--- |
| **`x8`** | System call number (`SYS_*`) | Preserved (or zeroed on fault-exit) | Never used for payload |
| **`x0`** | Argument `0` (often target `CapHandle`, PID, or fd) | Primary return value (`>= 0` success, `< 0` negated errno) | Overwritten with return status |
| **`x1`** | Argument `1` | Secondary return value (e.g., transferred `CapHandle` on `IPC_RECV`/`CALL`, or woken badge/pid) | Preserved if syscall does not specify secondary return, zeroed for errors |
| **`x2`–`x5`** | Arguments `2..5` (`SYS_IPC_*` inline payload words / flags / lengths) | Inline reply/received payload words (`IPC_RECV` / `IPC_CALL` reply registers when in register mode) | Clobbered on IPC receive; preserved on non-IPC syscalls unless specified |
| **`x6`–`x7`** | Reserved (`0`, MUST be ignored by current ABI v1) | Reserved (`0`) | Caller-saved |
| **`x9`–`x30`, `sp_el0`, `v0`–`v31`** | User context | Saved & restored verbatim across context switches (`UserContext` + FPU/NEON state) | Kernel NEVER leaks EL1 register values back to EL0 |

### Standardized Error Codes (`syscall/mod.rs:207-219`)
`EPERM (-1)`, `ENOENT (-2)`, `EBADF (-9)`, `ENOMEM (-12)`, `EACCES (-13)`, `EFAULT (-14)`, `EBUSY (-16)`, `EEXIST (-17)`, `EINVAL (-22)`, `ENOSYS (-38)`, `EADDRINUSE (-98)`, `ETIMEDOUT (-110)`, `ECONNREFUSED (-111)`.

All user pointers MUST pass `validate_user_buffer` (`>= USER_SPACE_START`, strictly `< USER_SPACE_END`) and per-page permission checks using centralized `copy_from_user` / `copy_to_user` (resolving via `AddressSpace::translate` -> `PHYS_DIRECT_MAP`) — raw dereferencing (`out_ptr as *mut T`) is forbidden.

---

## 2. System Call Table (Version 1 Recovery ABI)

IDs `0..=15` match existing [`syscall/mod.rs:12-27`](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs#L12-L27). IDs `16..=23` complete **`M4-B`** without renumbering existing calls.

| ID | Symbol | Phase | Arguments (`x0..x5`) | Return (`x0`, `x1`) | Capability / Security Requirement |
| :---: | :--- | :---: | :--- | :--- | :--- |
| `0` | `SYS_YIELD` | `M4-A` | `-` | `x0 = 0` | None |
| `1` | `SYS_WRITE` | `M4-A` | `x0=fd (1/2), x1=buf_ptr, x2=len (<=4096)` | `x0 = bytes_written` | `is_sandboxed`: requires `CapType::Device(0)` + `WRITE`; reads via `copy_from_user` |
| `2` | `SYS_EXIT` | `M4-A` | `x0=exit_code` | Does not return | Reclaims address space cleanly + notifies waiting parent |
| `3` | `SYS_GETPID` | `M4-A` | `-` | `x0 = current_pid` | None |
| `4` | `SYS_SCHED_HINT` | `M4-A` | `x0=SchedHint` | `x0 = 0 / EINVAL` | Validates bounded priority class |
| `5` | `SYS_CAP_MINT` | `M4-A` | `x0=src_handle, x1=new_rights, x2=badge` | `x0 = new_CapHandle` | Source must have `CapRights::GRANT` & valid non-zero generation; monotonic subset (`target ⊆ src`); CDT child recorded |
| `6` | `SYS_CAP_REVOKE` | `M4-A` | `x0=target_handle` | `x0 = revoked_count` | Rejects `gen == 0`; CDT recursive cross-process revocation (`M4-B`) |
| `7` | `SYS_IPC_SEND` | `M4-A` | `x0=ep_handle, x1=label, x2=d0, x3=d1, x4=xfer_cap, x5=flags/timeout_ms` | `x0 = 0 / err` | Requires `Endpoint` + `WRITE` (or `CALL`); `xfer_cap != 0` requires `GRANT` |
| `8` | `SYS_IPC_RECV` | `M4-A` | `x0=ep_handle, x1=out_msg_ptr (or 0 for reg-only), x2=timeout_ms` | `x0 = 0 / err, x1 = new_xfer_cap` | Requires `Endpoint` + `READ`; writes `El0Msg` via `copy_to_user` if `x1 != 0` |
| `9` | `SYS_IPC_CALL` | **`M4-B`** | `x0=ep_handle, x1=out_reply_ptr, x2=label_len, x3=d0, x4=xfer_cap, x5=timeout_ms` | `x0 = reply_label / err, x1 = reply_cap` | Replaces current `return 0` stub; atomically sends request + mints single-use kernel `ReplyCap` + blocks caller |
| `10` | `SYS_WAITPID` | `M4-A/B` | `x0=target_pid (0=any child), x1=status_ptr, x2=options (WNOHANG=1)` | `x0 = exited_pid` | Ownership/child relationship required; writes exit status via `copy_to_user` |
| `11` | `SYS_SPAWN` | **`M4-B`** | `x0=indbin_shm_cap, x1=manifest_ptr, x2=flags` | `x0 = child_pid` | Gated by `PolicyEngine` + cryptographic `INDBIN` signature/manifest check (not bare CRC!) + `AuditLog` |
| `12` | `SYS_FB_INFO` | `M4-A` | `x0=fb_dev_cap, x1=out_info_ptr` | `x0 = 0 / err` | Requires `CapType::Device(1)` + `READ`; writes `SyscallFbInfo` via `copy_to_user` |
| `13` | `SYS_TOUCH_POLL` | `M4-A` | `x0=touch_dev_cap, x1=out_event_ptr` | `x0 = count (0/1)` | Requires `CapType::Device(2)` + `READ`; pops from ring via `copy_to_user` |
| `14` | `SYS_SHM_MAP` | `M4-A` | `x0=mem_cap, x1=target_user_va, x2=prot_flags` | `x0 = mapped_va / err` | Requires `CapType::MemoryRegion` (attenuated by `READ`/`WRITE`); checks quota, page alignment, collision, and `refcount` increment |
| `15` | `SYS_TIME_GET` | `M4-A` | `x0=out_time_ptr` | `x0 = 0 / err` | Writes `SyscallTimeInfo` via `copy_to_user` |
| `16` | `SYS_IPC_REPLY` | **`M4-B`** | `x0=reply_label, x1=d0, x2=d1, x3=d2, x4=xfer_cap` | `x0 = 0 / err` | Consumes active per-thread kernel one-shot `ReplyCap`; wakes blocked `SYS_IPC_CALL` client atomically |
| `17` | `SYS_NOTIFY_CREATE` | **`M4-B`** | `-` | `x0 = notif_handle` | Allocates `NotificationObject`, returns `READ | WRITE | GRANT` handle |
| `18` | `SYS_NOTIFY_SIGNAL` | **`M4-B`** | `x0=notif_handle, x1=bits_u64` | `x0 = 0 / err` | Requires `CapType::Notification` + `WRITE`; atomically ORs `bits` and wakes waiter |
| `19` | `SYS_NOTIFY_WAIT` | **`M4-B`** | `x0=notif_handle, x1=clear_mask, x2=timeout_ms` | `x0 = signaled_bits_lo / err, x1 = hi/full` | Requires `CapType::Notification` + `READ`; returns accumulated 64-bit mask & clears masked bits |
| `20` | `SYS_SHM_UNMAP` | **`M4-B`** | `x0=mapped_user_va, x1=size_bytes` | `x0 = 0 / err` | Unmaps user PTEs, performs BBM + local/remote TLB shootdown **before** decrementing physical frame `refcount` |
| `21` | `SYS_MMAP` | **`M4-B`** | `x0=va_hint, x1=size, x2=prot` | `x0 = mapped_va` | Allocates private anonymous zeroed 4 KiB pages bounded by per-process memory quota (`M3` subframe pool) |
| `22` | `SYS_MUNMAP` | **`M4-B`** | `x0=va, x1=size` | `x0 = 0 / err` | Safe TLB-ordered unmap + refcount decrement |
| `23` | `SYS_CAP_DROP` | **`M4-A`** | `x0=handle` | `x0 = 0 / err` | Releases caller's own slot cleanly (without cascading parent authority unless owning child) |

*(Note: `SYS_NOTIFY_WAIT` returns full `u64` bitmask in `x0` as positive value if `bit 63 == 0`—i.e., notification signal channels use bits `0..62` with bit `63` reserved cleanly so `< 0` always unambiguously means negated errno, OR returns bitmask via optional pointer / `x1`.)*

---

## 3. Inline Register IPC vs. Zero-Copy Shared Memory

IND OS separates **control-plane coordination** from **bulk data transfer**:

| Attribute | Inline Register IPC (`SYS_IPC_SEND` / `RECV` / `CALL` / `REPLY`) | Bulk Zero-Copy Shared Memory (`CapType::MemoryRegion` + `SYS_SHM_MAP`) |
| :--- | :--- | :--- |
| **Payload Capacity** | `1` 64-bit label + up to `4 x u64` data words (`40 B` logical `IpcMessage`) + up to `1` transferred `CapHandle` | Arbitrary page-aligned (`N * 4 KiB`) shared buffers: scanout framebuffers, touch/audio rings, UFS/network DMA descriptors |
| **Copies** | Register-to-register (`<= 4` words) or bounded `40 B` `copy_to_user` | **Zero copies**: physical pages mapped simultaneously into producer and consumer `TTBR0` with attenuated RWX permissions |
| **Synchronization** | Kernel rendezvous (caller/server block directly in endpoint wait queue) | Producer/consumer lock-free ring indices in SHM paired with asynchronous `SYS_NOTIFY_SIGNAL`/`WAIT` doorbell |
| **Lifetime & Revocation** | Ephemeral message copy; transferred capability enters CDT under sender's source slot | Controlled by `MemoryRegion` refcounts; `SYS_CAP_REVOKE` revokes grant **and forces owner/child SHM PTE unmap + TLB shootdown** (`SYS_SHM_UNMAP` / process exit) |

### Canonical User Buffer Wire Format (`pack_ipc_msg_bytes` compatible)
[`kernel/src/syscall/mod.rs:177`](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs#L177) defines the existing 40-byte wire layout matching `El0Req.io_words[0..5]` in [`userspace/libindus/src/el0_abi.rs`](file:///Users/dhan/IndOS/userspace/libindus/src/el0_abi.rs):
- Offset `+0..+8`: `label: u64` (sender badge injected by kernel into high bits or `io_words[5]` when endpoint cap carries non-zero `badge`)
- Offset `+8..+16`: `data[0]: u64`
- Offset `+16..+24`: `data[1]: u64`
- Offset `+24..+32`: `data[2]: u64`
- Offset `+32..+40`: `data[3]: u64`
- `x1` on `SYS_IPC_RECV` return: newly minted destination `CapHandle` (if `cap_transfer` was present; `0` if none).

---

## 4. Capability Transfer, Reply Authority, Blocking, & Fairness Semantics

### A. Capability Transfer (`cap_transfer` in `SEND`/`CALL`/`REPLY`)
1. Sender handle MUST have **non-zero generation**, valid slot in caller's `CapTable`, and **`CapRights::GRANT`** (except granting a newly derived object with empty transfer rights fails cleanly with `EPERM`).
2. Destination rights MUST preserve monotonic attenuation (`transferred_rights ⊆ sender_rights`).
3. Kernel allocates a slot in the receiver's `CapTable` and links a CDT edge `(sender_pid, sender_slot) -> (receiver_pid, receiver_slot)` (`DEF-P0-15`), **except** on a `SEND`/`CALL` transfer failure (receiver slot table full `ENOMEM` or blocked sender cancelled), where partial destination insertion is rolled back cleanly before returning error to sender.

### B. Reply Authority & Lifetime (`SYS_IPC_CALL` / `SYS_IPC_REPLY` — `M4-B`)
1. When client invokes `SYS_IPC_CALL(ep_handle, ...)`:
   - Server receives client's message and kernel associates a **single-use, non-transferable, non-mintable kernel `ReplyCap`** directly with the server's active servicing thread context (storing `(expected_client_pid, ipc_seq)`).
2. `ReplyCap` lifetime is **strictly one-shot**:
   - Calling `SYS_IPC_REPLY` consumes and invalidates `ReplyCap` atomically while delivering the reply directly to the sleeping client (no separate endpoint contention or client forgeable spoof).
   - If the server crashes (`SYS_EXIT`) or overwrites its reply slot via another `SYS_IPC_RECV` without replying, the kernel automatically destroys the pending `ReplyCap` and wakes the waiting client with `ECONNREFUSED`.
   - If the client is killed (e.g., `OOM_KILLER` or timeout `ETIMEDOUT`) while awaiting reply, `ipc_seq` mismatches so a late server `SYS_IPC_REPLY` safely becomes a no-op returning `EBADF` instead of corrupting a reused thread/PID.

### C. Blocking, Cancellation & Endpoint Fairness (`M4-A` / `M4-B`)
1. **Queue Discipline (`M4-B`):** Replace the current 1-slot `Option<EndpointState>` (`EBUSY` on 2nd waiter in `ipc/endpoint.rs:103`) with bounded **intrusive FIFO wait queues** (`sender_queue`, `receiver_queue`, capacity `MAX_PROCESSES`) so `N` clients calling `logd` or `uxd` never fail with spurious `EBUSY` or starve.
2. **Idle Guarantee (`M4-A`):** When all runnable processes are blocked in `SYS_IPC_SEND`/`RECV`/`CALL` or `SYS_NOTIFY_WAIT`, `SCHEDULER` switches to the per-CPU kernel **`Idle` task (`wfi`)** rather than calling `terminate_current_process(-11)` (`syscall/mod.rs:482, 549`).
3. **Timeout & Cancellation:** Finite `timeout_ms` queues a timer wakeup deadline; expiry or task termination cleanly unlinks the process from the endpoint's wait queue, restores its `CapTable` if a pending capability transfer had not committed, and returns `ETIMEDOUT`.

---

## 5. Notification Coalescing & Event Ring-Buffer Overflow (`M4-B` / `M7`)

1. **Notifications (`SYS_NOTIFY_*`):**
   - Each `NotificationObject` holds an atomic **`u64` bitmask (`bits 0..62` user/IRQ payload; bit `63 == 0`)**.
   - Multiple signals before a consumer wakes are **coalesced via bitwise OR** (`word |= new_bits`) without allocating memory or dropping source identity per bit. Calling `SYS_NOTIFY_WAIT(handle, clear_mask, timeout)` atomically fetches and clears `(val & clear_mask)` cleanly.
2. **High-Frequency Ring-Buffer Overflow Policy (SHM / Input / USB):**
   - Lossless control events (`IPC`, `DriverMessage` IRQ notifications): Bounded queues return explicit `EBUSY` / backpressure + signal `Notification` bit on slot drain rather than silent overwrites.
   - Real-time sample streams (`UX_INPUT_QUEUE` touch samples in `syscall/mod.rs:66`, `TouchIngestRing`, telemetry rings): Explicit **head-drop oldest or tail-drop newest policy with monotonic `dropped_count: u32` counter** exposed inside the ring header so EL0 consumers (`uxd`, `logd`) detect overrun immediately instead of reading torn entries.

---

## 6. Shared-Memory Ownership & Revocation

1. **Physical Backing Tracking:** Every `CapType::MemoryRegion { base, size }` or allocated SHM object references a kernel `ShmObject` recording physical page list/run, `MemoryPoolKind` (Normal RAM vs validated Device MMIO), and per-4K physical frame `refcount`.
2. **Map Permission Rules:** `SYS_SHM_MAP(mem_cap, va, prot)` requires `(prot ⊆ mem_cap.rights)`. Mapped PTEs never set execute permission (`UXN=1`, `PXN=1`) unless an explicit `EXEC` right exists; `SHM` regions are always non-executable (`UXN=1`).
3. **Unmap & Revocation:**
   - Voluntary `SYS_SHM_UNMAP` or process exit clears PTEs, executes BBM + TLBI (+ remote CPU ack on SMP) **before** decrementing `refcount`.
   - **`SYS_CAP_REVOKE` on a `MemoryRegion` / shared `KObject`:** Marks the backing grant revoked **and** walks active mappings recorded on the CDT node / `ShmObject` to unmap child PTEs + issue TLB shootdown before reporting revocation complete—guaranteeing a revoked untrusted app cannot retain stale read/write access via an already-mapped TLB/page-table entry.

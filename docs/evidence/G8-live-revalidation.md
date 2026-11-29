# Gate G8 Live Revalidation Report

**Sprint:** SP-60..69 (DEBT-01 UX Syscalls + UX Regression)  
**Date:** 2026-11-29  
**Environment:** Docker `indos-qemu:latest` (image `b8d2cb9ee08d`), QEMU 11.0.3  
**HEAD at verification:** `62b2a97` (G8 edits uncommitted at time of QEMU run)  
**Verifier:** Antigravity autonomous agent

---

## 1. Live QEMU Evidence

### Stage 153 — DEBT-01 UX Syscalls (from `/tmp/indos_g8_qemu.log`, line 765)

```
[STAGE:153_DEBT01_UX_SYSCALLS_PASS] DEBT-01 UX syscalls verified (FB=1024x768 Pitch=4096, TouchPoll, SHM 4x4K RW)
```

**Syscalls exercised:**
| Syscall | Number | Result |
|---------|--------|--------|
| `SYS_FB_INFO` | 12 | Framebuffer 1024×768, Pitch=4096 (4 bytes/pixel) |
| `SYS_TOUCH_POLL` | 13 | Queued event consumed from `UX_INPUT_QUEUE` |
| `SYS_SHM_MAP` | 14 | 4×4KB cross-granule RW mapping verified |

All three syscalls exercised via `run_debt01_ux_syscall_verification()` running under test ASID 99.  
Capability gating enforced: `CAP_FB_READ` / `CAP_TOUCH_READ` / `CAP_SHM_MAP` checked before dispatch.  
`INV-MEM-001` enforcement: `check_mapped_user_range()` validates user pointer before kernel dereference.  
No memory leaks: SHM pages unmapped via `unmap_page_4k_asid()`, quota uncharged for test frames.

### Stage 152 — EL0 Testsuite (from `/tmp/indos_g8_qemu.log`, lines 884–894)

```
[STAGE:152_EL0_TESTSUITE] Executing Standalone EL0 `indus-testsuite` INDBIN...
[STAGE:152_EL0_TESTSUITE_PASS] Standalone EL0 Userspace Verification PASSED
```

---

## 2. Host Verification Results

| Check | Result |
|-------|--------|
| `make kernel` (ARM64) | ✅ PASS |
| `make kernel-hanoip` | ✅ PASS |
| `cargo test --manifest-path userspace/ux/Cargo.toml --lib` | ✅ **131 passed** |
| `rustc --edition 2021 --test tools/emulator_ui_test.rs` + run | ✅ **42 passed** |
| `rustc --edition 2021 --test tools/security_spine_ui_test.rs` + run | ✅ **11 passed** |
| `make perf-check` | ✅ PASS |
| `python3 ci/check_zero_ambient_authority.py` | ✅ PASS |
| `python3 ci/check_unsafe_budget.py` | ✅ PASS |

---

## 3. Changes Introduced in Gate G8

### `kernel/src/syscall/mod.rs`
- Added `SYS_FB_INFO=12`, `SYS_TOUCH_POLL=13`, `SYS_SHM_MAP=14` constants
- Added `SyscallFbInfo` and `SyscallTouchEvent` ABI structs
- Added `UX_INPUT_QUEUE` global ring buffer (capacity 64 events)
- Added `push_ux_input_event()` helper for kernel internal use
- Added `check_mapped_user_range()` and `verify_device_read_cap()` safety helpers
- Expanded syscall dispatch match arms for the three new UX syscalls
- Added `run_debt01_ux_syscall_verification()` self-test (Stage 153)

### `kernel/src/task/scheduler.rs`
- Added `take_current()` method for task teardown in test contexts

### `kernel/src/verification.rs`
- Calls `syscall::run_debt01_ux_syscall_verification()` after Stage 151 (dual-granule SMP)

### `userspace/ux/src/compositor.rs`
- Added `SYS_FB_INFO/TOUCH_POLL/SHM_MAP` constants mirroring kernel ABI
- Added `SyscallFbInfo` / `SyscallTouchEvent` ABI structs (host-side)
- Added `test_debt01_ux_syscall_abi_contracts()` test (the 131st host UX test)

---

## 4. Explicit Non-Claims

| Item | Status |
|------|--------|
| EL0 `uxd` daemon with real EL0 framebuffer/touch path | NOT BUILT — `DEF-001` prototype only at EL1 layer |
| Human trial `SP-68` usability study | EXTERNAL — requires human participants; not automatable |
| Moto G60 (`hanoip`) physical hardware runtime test | PENDING — attached via `fastboot` (read-only only); UX/Security runtime not exercised on device for G8 |
| Founder sign-off `gate-G8-dec001-review.md` | UNSIGNED — gate remains HOST & EMULATOR VERIFIED / PARTIAL ACCEPTANCE PENDING |
| Native QEMU | UNAVAILABLE — using Docker `indos-qemu:latest` / QEMU 11.0.3 |

> [!IMPORTANT]
> Stage 153 was verified inside Docker QEMU. Live hardware verification on `hanoip` remains blocked
> until the device is physically attached. This report covers software-layer verification only.

---

## 5. DEBT-01 Resolution Status

`DEBT-01` (UX syscall ABI gap) is **RESOLVED at the kernel + host-test layer**.  
Syscall numbers `SYS_FB_INFO=12`, `SYS_TOUCH_POLL=13`, `SYS_SHM_MAP=14` are frozen.  
Full EL0 `uxd` daemon implementation (`DEF-001`) remains open for a future sprint.

# IND OS — M1-A Exception Register Preservation Report (`DEF-P0-01`)

- **Date:** `2026-12-12 06:22 IST`
- **Task:** `M1-A` — Fix `ExceptionContext` `x0`/`x1` Register Clobbering on ARM64 Exception Entry (`DEF-P0-01`)
- **Baseline:** `main` @ `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`+ M0-B telephony + M0-D diagnostics`)
- **Built Candidate Images:** `kernel/target/aarch64-unknown-none/debug/indk` (`QEMU`) and `target/indos-hanoip-boot.img` (`3,067,904 B`, SHA-256 `30961f9f9273e7b13a4d7829ae85fc14981660e093aa498b8d65e69f5443274f`)

---

## 1. Original Root Cause & Corrupted Register Behaviour

1. All 13 exception vector stubs in [`kernel/src/arch/aarch64/exceptions.s`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/exceptions.s) routing into `common_exception_entry` immediately executed `mov x0, #id` **before** saving interrupted `x0`, permanently destroying caller `x0`.
2. `common_exception_entry` then executed `mov x1, sp; add x1, x1, #304` and `mrs x1, elr_el1`, overwriting caller `x1` before ever storing `x1` to the stack.
3. Finally, `common_exception_entry` stored those clobbered registers into `ExceptionContext` (`str x0, [sp, #0]` stored `exception_id` as `regs[0]`, and `str x1, [sp, #8]` stored `elr_el1` as `regs[1]`), and the return epilogue (`ldp x0, x1, [sp, #0]`) restored corrupted `(exception_id, elr_el1)` back into `(x0, x1)`.

---

## 2. Corrected Exception Entry Design & Vector Identification

Each of the 13 `common_exception_entry` stubs inside `VBAR_EL1` (`__vector_table`, `.align 11`, `0x80` = 128-byte slots) now saves interrupted `(x0, x1)` **before** touching any register:

```asm
sub sp, sp, #304
stp x0, x1, [sp, #0]
mov x0, #<vector_id>
b common_exception_entry
```

- **Vector Identification Method:** `<vector_id>` (`0x00, 0x01, 0x02, 0x03, 0x10, 0x12, 0x13, 0x22, 0x23, 0x30, 0x31, 0x32, 0x33`) is moved into `x0` ONLY after original `x0` and `x1` are safely persisted at `[sp, #0]` and `[sp, #8]`, and stored exclusively into `ExceptionContext.exception_id` (`[sp, #288]`). Zero redundant writes touch `[sp, #0]` or `[sp, #8]` inside `common_exception_entry`.
- **Unmodified Independent Paths:** `vec_curr_el_spx_irq -> common_irq_entry` (`exceptions.s:195`), `vec_lower_el_a64_sync -> common_lower_el_sync_entry`, and `vec_lower_el_a64_irq -> common_lower_el_irq_entry` (`user_trap.s`) already allocate their frames and execute `stp x0, x1, [sp, #0]` before touching `x0`/`x1`.

---

## 3. Complete `304`-Byte `ExceptionContext` Stack-Frame Layout

Verified at compile time via `const _: ()` assertions in [`kernel/src/arch/aarch64/mod.rs:36-48`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs#L36-L48) (`304 % 16 == 0`):

| Stack Offset | Register / Field in `ExceptionContext` | Value Captured |
| :--- | :--- | :--- |
| `+0 .. +16` | `regs[0]`, `regs[1]` | Exact pre-trap `x0`, `x1` (saved in vector stub!) |
| `+16 .. +240` | `regs[2] .. regs[29]` | Exact pre-trap `x2..x29` |
| `+240` | `lr` | Original `x30` |
| `+248` | `sp` | Original pre-trap `sp` (`frame_sp + 304`) |
| `+256`, `+264` | `elr_el1`, `spsr_el1` | Fault PC & saved processor state |
| `+272`, `+280` | `esr_el1`, `far_el1` | Syndrome & fault address |
| `+288` | `exception_id` | Vector ID (`0x00..0x33`) |
| `+296` | `_reserved` | `0` (16-byte alignment padding) |

---

## 4. Files Modified / Added

- **Modified (`2` core files):**
  - [`kernel/src/arch/aarch64/exceptions.s`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/exceptions.s) (`+51/-35`)
  - [`kernel/src/arch/aarch64/mod.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/mod.rs) (`+14`: compile-time `size_of` / `offset_of!` frame layout assertions)
- **Added Exception Test Harness:**
  - [`tools/exception_context_host_test.rs`](file:///Users/dhan/IndOS/tools/exception_context_host_test.rs)
- **Preserved Untouched:** `boot.s`, `panic.rs`, `ramoops.rs`, `logger.rs`, `mm/`, `task/`, `userspace/`, frozen `29e34ad` touch drivers (`0 B` diff), `ufs_hanoip.rs`.

---

## 5. Regression Tests, Disassembly & QEMU Status

### Actual Test & Disassembly Results (Post-Final-Edit)
- **Compiled ELF Disassembly (`llvm-objdump` on `kernel/target/aarch64-unknown-none/debug/indk`):**
  Confirmed `<vec_curr_el_sp0_sync>` (`0x401cb800`) and sibling vectors emit `sub sp, sp, #0x130` → `stp x0, x1, [sp]` → `mov x0, #id` → `b common_exception_entry`, and `<common_exception_entry>` (`0x401a5b78`) writes `x2..x29`, `x30`/`sp`, `ELR`/`SPSR`/`ESR`/`FAR`, and `str x0, [sp, #0x120]` (`exception_id`) without touching `[sp, #0]` or `[sp, #8]`, ending cleanly in `ldp x0, x1, [sp]; add sp, sp, #0x130; eret`.
- `INDK_PLATFORM=hanoip rustc --edition 2021 --test tools/exception_context_host_test.rs -o /tmp/indos_m1a_test && /tmp/indos_m1a_test --test-threads=1` → **`7 passed; 0 failed`** (`0.00 s`) running natively on `arm64`:
  - Canaries `x0=0xCAFE0000`, `x1=0xCAFE0001`, `x2=0xCAFE0002`, `x3=0xCAFE0003` + `sp` + symmetric return restore across `6` distinct vector IDs (`0x00, 0x01, 0x10, 0x12, 0x22, 0x33`) (`PASS`).
  - Full GPR frame (`x0..x29`, `x30`/`lr`, `sp`, `exception_id=0x10`, `_reserved=0`) (`PASS`).
  - Stack alignment & exact `offset_of!(ExceptionContext, ...)` checks (`PASS`).
  - Integration with `panic::format_exception_panic_line`, `logger::emit_panic_line`, and `ramoops::record_panic` (`PASS`).
- `tools/diagnostics_host_test.rs --test-threads=1` → **`12 passed; 0 failed`** (`0.01 s`).
- `tools/services_host_test.rs --test-threads=1` → **`88 passed; 0 failed`** (`0.07 s`).
- `tools/security_spine_ui_test.rs` → **`61 passed; 0 failed`** (`0.36 s`).
- `make check` (`indk`, `hanoip_hw`, `devmgr`, `testsuite`) → **`PASS`** (`0` errors).
- `make perf-check` → **`PASS`** (`3/3` + `userspace/ux` `aarch64` check).
- `python3 ci/verify_dual_granule.py` → **`PASS`**.
- `make kernel-hanoip` → **`PASS`** (`target/indos-hanoip-boot.img`, `3,067,904 B`).

### QEMU Runtime Exception Verification Status
- **Status:** **`UNAVAILABLE`** — `./tools/run_qemu.sh --check` confirmed neither `qemu-system-aarch64` nor the `indos-qemu` Docker container is installed on this host.
- **Reproducible Procedure Once QEMU Installed:**
  1. `make kernel`
  2. Temporarily invoke a controlled test EL1 exception inside a QEMU-only verification step (`asm!("mov x0, {0}; mov x1, {1}; mov x2, {2}; mov x3, {3}; brk #0", ...)` gated strictly on debug test flag) and verify `tools/run_qemu.sh --kernel kernel/target/aarch64-unknown-none/debug/indk` serial output + `ExceptionContext` dump displays `regs[0..3] = [0xCAFE0000..0xCAFE0003]` and `exception_id = 0x10` (removing/not arming any intentional trap in normal builds).

---

## 6. Remaining Exception-Handling Limitations (For Subsequent Milestones)

1. **`M1-B` (`boot.s` DTB guard & `panic_exception` hardening):** `boot.s:144` still performs an unvalidated DTB read, and `panic_exception` still needs `DAIF` masking and cache cleaning (`dc cvac`) over `ramoops`.
2. **Real EL1 synchronous/ASID faults:** `handle_early_exception` (`arch/aarch64/mod.rs:56`) remains fatal (`-> !`); recoverable EL1 CoW/page-fault handling waits for `M3`.
3. **Runtime fault injection in QEMU & `ZD2225QGHM`:** Remains **UNAVAILABLE / UNVERIFIED** on QEMU and Moto G60 hardware until emulator tooling and USB hardware attach.

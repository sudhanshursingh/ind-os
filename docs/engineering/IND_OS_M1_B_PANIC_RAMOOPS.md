# IND OS — M1-B Panic Reliability, Ramoops Persistence & Early DTB Safety (`DEF-P0-12`)

- **Date:** `2026-12-12 06:30 IST`
- **Task:** `M1-B` — Early DTB Pointer/Header Guard (`boot.s`), Interrupt-Masked Panic Entry (`panic.rs`), & Torn-Safe `ramoops` Persistence (`ramoops.rs`)
- **Baseline:** `main` @ `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`+ M0-B + M0-D + M1-A`)
- **Built Images:** `kernel/target/aarch64-unknown-none/debug/indk` (`QEMU`) and `target/indos-hanoip-boot.img` (`3,067,904 B`, SHA-256 `50eb2c9b1cbf701d9030d53a4b37edb6d1d6b5d3a57be3d906dbcd8117c1f3d6`)

---

## 1. Original Defects Addressed

1. **Unsafe DTB Handoff (`boot.s:140-166`):** `boot.s` executed `ldr w1, [x0]` without checking alignment, low `< 4 KiB` addresses, or canonical 48-bit physical bounds, silently mapped `x0 == 0` / bad magic to `kernel_main(0)` (`FALLBACK_*` memory defaults), omitted FDT header `totalsize`/`off_dt_*` checks, and left `.Ldtb_corrupted_panic` unused.
2. **Interrupt Re-Entrancy in Panic Paths (`panic.rs`):** Neither `panic_exception(&ExceptionContext)` nor `#[panic_handler]` masked `DAIF` on entry or guarded against recursive panic depth, leaving crash recording vulnerable to timer/peripheral IRQ re-entry and infinite fault recursion.
3. **Unordered & Untyped Ramoops Header (`ramoops.rs`):** Header overwrote `[0..28]` without store ordering (`dsb st`) between payload ring bytes and header publication, omitted explicit commit version/type/dual-sequence torn-write protection, lacked reusable cache-line range alignment helpers, and needed strict discrimination between torn crash text vs. arbitrary binary corruption.

---

## 2. Early Boot DTB Validation (`kernel/src/arch/aarch64/boot.s`)

Before calling `kernel_main(x0)`, `boot.s` enforces deterministic pointer + FDT v0.4 header validation on incoming `x19`:
1. Null check (`cbz x0 -> .Ldtb_corrupted_panic`).
2. Lower-bound `< 0x1000` (`4 KiB`) and upper physical bound `>= 48-bit` (`lsr x1, x0, #48; cbnz x1`) -> `.Ldtb_corrupted_panic`.
3. Alignment check (`tst x0, #0x3`) -> `.Ldtb_corrupted_panic` before dereferencing `[x0]`.
4. Big-endian magic `0xd00dfeed` at `+0x00`.
5. `totalsize` at `+0x04` within `[40, 16 MiB]`.
6. `off_dt_struct` (`+0x08`) and `off_dt_strings` (`+0x0c`) within `[40, totalsize)`.
7. 64-bit overflow-free range check: `off_dt_strings + size_dt_strings <= totalsize` and `off_dt_struct + size_dt_struct <= totalsize`.
- **Fail-Safe `.Ldtb_corrupted_panic` (`0x40080218` in ELF):** Zeroes `x0`, executes `msr daifset, #0xf`, and halts permanently in `wfe` without ever entering `kernel_main` or fabricating default RAM maps.

---

## 3. Panic Entry Sequence & `DAIF` Handling (`kernel/src/panic.rs`)

Both `panic_exception(&ExceptionContext)` (dispatched from `M1-A`-preserved `exceptions.s` → `handle_early_exception`) and `#[panic_handler]` begin with:
1. **`mask_all_interrupts_on_panic()`** → emits `msr DAIFSet, #0xf; isb` (`0x4017de48` in ELF `panic_exception`) and sets `PANIC_DAIF_MASKED`.
2. **Recursion protection (`PANIC_DEPTH.fetch_add(1)`):** Only depth `0` (`begin_panic_diagnostics` / `panic_exception` first entry) records to `logger::emit_panic_line`, `ramoops::record_panic_with_type` (`try_lock`, zero heap, zero USB/UFS dependency), early UART (`!hanoip`), and guarded emergency framebuffer banner (`hanoip`, `AT S1E1W`-verified). Nested re-entry skips directly to halted `wfe`.
3. **Termination:** Loops on `wfe` (under `target_arch = "aarch64"` non-test) with `DAIF` masked, never returning into an unrecoverable exception.

---

## 4. Ramoops Memory Attributes, Cache Strategy & Two-Phase Commit (`kernel/src/hal/platform/ramoops.rs`)

### A. Mapping Attributes (`PTE_ATTR_NORMAL_NC`)
Verified in [`kernel/src/mm/page_table.rs:145-148, 561, 1843`](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs#L145-L148): `cont_splash_region` (`fb_start..fb_end`, containing the `256 KiB` `ramoops` tail via `compute_safe_ramoops_phys`) is mapped with **`PTE_ATTR_NORMAL_NC`** (`MAIR` Index 2: Normal Non-Cacheable).
- **Resulting Cache Requirement:** On `NormalNonCacheable` mappings (`RamoopsMappingMode::NormalNonCacheable`), CPU writes bypass write-back L1/L2 D-caches directly to Point of Coherency (`PoC`), so superfluous `dc cvac` instructions are omitted.
- **General Cache Helper (`NormalWriteBack` support):** Implemented `align_dcache_line_range(addr, len, line_size)` (aligned to runtime `CTR_EL0.DminLine` via `hanoip_resources::dcache_line_size`) and `persist_ramoops_range` issuing `dc cvac` + `dsb sy` when mapped `NormalWriteBack`.

### B. `64`-Byte Crash Record Header (`RamoopsHeader`, `version = 1`) & Commit Protocol
Maintains full 64-byte size (`const _: ()` asserted) and v0 compatibility inside existing unused bytes `+28..+64`:
- `+0`: `magic` (`RAMOOPS_MAGIC`), `+8`: `boot_seq`, `+12`: `write_head`, `+16`: `total_written`, `+20`: `panic_recorded`, `+24`: `crc32` (digest over `[0..24] + [28..64] + ring`), `+28`: `version = 1`, `+32`: `commit_seq` (pre-commit sequence), `+40`: `record_type` (`None=0, BootLog=1, Panic=2, Exception=3`), `+44`: `last_record_len`, `+48`: `commit_seq_end` (post-commit sequence).
- **Ordering (`commit_record_bytes`):**
  1. Write ring bytes (`phys_va + 64 + pos`) cleanly, incrementing `wrapped_bytes` on wrap.
  2. Issue Phase 1 barrier (`persist_ramoops_range(ring)` → `dsb sy`) so payload reaches DRAM **before** header publication.
  3. Increment `commit_seq`, write header (`commit_seq == commit_seq_end` + checksum), and issue Phase 2 barrier (`dsb sy`).

### C. Warm-Reboot Recovery (`parse_and_reset_backing`)
1. Reads full `phys_va` header + ring into RAM buffer before modifying persistent backing.
2. **Clean Commit (`magic` valid, `version <= 1`, `commit_seq == commit_seq_end`, `crc32` valid):** Extracts `prev_tail`, `prev_boot_seq`, `prev_commit_seq`, `prev_record_type`, `prev_panic` cleanly.
3. **Torn/Incomplete Commit (`magic` valid, `version <= 1`, mismatching `commit_seq` or digest):** Salvages printable ASCII crash lines (requiring marker `[` or `P` and `>= 4` valid bytes) with `prev_partial_recovery = true`; random binary garbage returns `prev_len = 0`.
4. **Invalid Magic / Future Version:** Rejected (`prev_len = 0`, `boot_seq = 1`).
5. **Only after extraction** resets backing ring & writes new header (`boot_seq = prev_boot + 1`).

---

## 5. Files Modified / Added

- **Modified (`3` source files):**
  - [`kernel/src/arch/aarch64/boot.s`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s) (`+63/-13`)
  - [`kernel/src/panic.rs`](file:///Users/dhan/IndOS/kernel/src/panic.rs) (`+156/-91`)
  - [`kernel/src/hal/platform/ramoops.rs`](file:///Users/dhan/IndOS/kernel/src/hal/platform/ramoops.rs) (`+384/-142`)
- **Documentation Updated:**
  - [`IND_OS_DIAGNOSTICS_ARCHITECTURE.md`](file:///Users/dhan/IndOS/IND_OS_DIAGNOSTICS_ARCHITECTURE.md)
  - [`IND_OS_M1_B_PANIC_RAMOOPS.md`](file:///Users/dhan/IndOS/IND_OS_M1_B_PANIC_RAMOOPS.md)
- **Added Test Harness:**
  - [`tools/m1b_panic_ramoops_test.rs`](file:///Users/dhan/IndOS/tools/m1b_panic_ramoops_test.rs)

---

## 6. Verification Results (Post-Final-Edit)

| Check / Command | Observed Result | Status |
| :--- | :--- | :---: |
| `INDK_PLATFORM=hanoip rustc --edition 2021 --test tools/m1b_panic_ramoops_test.rs && ... --test-threads=1` | **`6 passed; 0 failed`** (`0.01 s`, covers native ARM64 DTB validation on QEMU DTB & real `hanoip.dtb` + all invalid/null/misaligned/offset cases, DAIF & recursion guard, cache alignment, commit seq, torn write, garbage/version reject, warm-reboot sequence) | **PASS** |
| `tools/exception_context_host_test.rs --test-threads=1` (`M1-A` preserved) | **`8 passed; 0 failed`** (`0.01 s`) | **PASS** |
| `tools/diagnostics_host_test.rs --test-threads=1` (`M0-D` preserved) | **`13 passed; 0 failed`** (`0.01 s`) | **PASS** |
| `tools/services_host_test.rs --test-threads=1` (`M0-B` preserved) | **`88 passed; 0 failed`** (`0.08 s`) | **PASS** |
| `tools/security_spine_ui_test.rs` | **`61 passed; 0 failed`** (`0.37 s`) | **PASS** |
| `make check` (`indk`, `hanoip_hw`, `devmgr`, `testsuite`) | **`PASS`** (`0` errors) | **PASS** |
| `make perf-check` | **`PASS`** (`3/3` + `userspace/ux` `aarch64`) | **PASS** |
| `python3 ci/verify_dual_granule.py` | **`PASS`** (`Dual-Target Compilation` verified) | **PASS** |
| `make kernel` + `make kernel-hanoip` | Built ELF + `target/indos-hanoip-boot.img` (`3,067,904 B`) | **PASS** |
| `llvm-objdump` on `indk` ELF | Confirmed `_start+0x150..0x224` DTB checks + `panic_exception` `msr DAIFSet, #0xf; isb` | **PASS** |
| `git diff --stat 29e34ad` frozen touch & UFS baselines | **`0 B` diff** | **INTACT** |
| Live QEMU & Moto G60 (`ZD2225QGHM`) warm-reboot persistence | Host lacks `qemu-system-aarch64` / phone disconnected | **UNAVAILABLE / UNVERIFIED** |

---

## 7. Remaining Limitations

1. Live QEMU fault/DTB rejection & Moto G60 (`ZD2225QGHM`) physical warm-reboot `ramoops` DRAM persistence remain **UNAVAILABLE / UNVERIFIED** until QEMU and hardware USB access are present.
2. Core IRQ spinlock discipline (`DEF-P0-02` / **`M1-C`**) and `ICC_SRE_EL2` / errata verification (**`M1-D`** / **`M1-E`**) are next in the `M1` sequence.

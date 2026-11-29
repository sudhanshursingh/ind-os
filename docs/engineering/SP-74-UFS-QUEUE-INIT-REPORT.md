# IndOS Engineering Report — UFS Queue Initialization & Host-Side Safety Model

**Commit:** `c51ec09`  
**Parent:** `c23d193`  
**Branch:** `main`  
**Date:** 2026-11-29  
**Target:** Moto G60 (`hanoip` / SM7150 / UFSHCI 2.1)  
**Mode:** Source-only development, host-side testing only  
**Hardware authorization:** NONE — no physical device operation of any kind performed

---

## 1. Scope

This report covers four tasks from the IndOS Engineering Directive for UFS Queue Initialization & Host-Side Safety Model:

| Task | Description | Result |
|------|-------------|--------|
| **Task 1** | Fix `configure_lists()` full-ring zeroing defect | ✅ Fixed |
| **Task 2** | Add host-side descriptor-slot safety tests | ✅ 4 sub-tests added |
| **Task 3** | DTB `vdda-phy-supply` / `vdda-pll-supply` extension | ✅ Implemented |
| **Task 4** | Regressions — `dtb.rs`, `ufs_hanoip.rs`, `make check` | ✅ All pass |

---

## 2. Task 1 — `configure_lists()` Descriptor-Ring Initialization Fix

### 2.1 Defect

**File:** [`kernel/src/drivers/ufshci.rs`](file:///Users/dhan/IndOS/kernel/src/drivers/ufshci.rs)  
**Function:** `UfshciController::configure_lists()`

The previous implementation wrote only **slot 0** of each descriptor ring before programming hardware base addresses:

```rust
// BEFORE (buggy):
let zero_utrd  = [0u8; core::mem::size_of::<UtrdDescriptor>()];   // 32 B (1 slot)
let zero_utmrd = [0u8; core::mem::size_of::<UtmrdDescriptor>()]; // 80 B (1 slot)
self.bus.dma_write_bytes(utrl,  &zero_utrd,  &bus_cap);  // writes 32 B  → slot 0 only
self.bus.dma_write_bytes(utmrl, &zero_utmrd, &bus_cap);  // writes 80 B  → slot 0 only
self.bus.dma_sync_to_device(utrl,  1024, &bus_cap);  // syncs 1024 B — but only 32 B were zeroed!
self.bus.dma_sync_to_device(utmrl, 1024, &bus_cap);  // syncs 1024 B — wrong length (should be 640 B)
```

**Two defects in the previous code:**

1. **Stale data in slots 1–31 (UTRL) and 1–7 (UTMRL):** Only slot 0 of each ring was zeroed. The remaining 31 UTRD slots (992 bytes) and 7 UTMRD slots (560 bytes) retained whatever data was left by the allocator, which the hardware would read as valid descriptors after the RSR run-stop bits were set.

2. **Wrong `dma_sync_to_device` length for UTMRL:** The UTMRL ring is 640 bytes (8 × 80 bytes), but `1024` was passed to `dma_sync_to_device`. This meant cache maintenance was applied to 384 bytes of uninitialized data beyond the UTMRL ring (into UCD territory).

### 2.2 DMA Arena Layout (confirmed from source constants)

```
Offset  Length   Ring / Region
0x0000  1024 B   UTRL ring  — 32 × sizeof(UtrdDescriptor)  = 32 × 32 B
0x0400   640 B   UTMRL ring —  8 × sizeof(UtmrdDescriptor) =  8 × 80 B
0x0800   ...     UCD / Command Descriptor area
0x1000   ...     Bounce buffer (4 KiB page-aligned)
0x2000           Arena end (one 16 KiB FRAME_ALLOCATOR frame)
```

Total descriptor ring storage: **1664 bytes** — safely within the 8192-byte (0x2000) arena.

### 2.3 Fix Applied

```rust
// AFTER (fixed):
const UTRL_RING_BYTES: usize = 32 * core::mem::size_of::<UtrdDescriptor>(); // 1024 B
const UTMRL_RING_BYTES: usize = 8 * core::mem::size_of::<UtmrdDescriptor>(); // 640 B
let zero_utrl  = [0u8; UTRL_RING_BYTES];
let zero_utmrl = [0u8; UTMRL_RING_BYTES];
self.bus.dma_write_bytes(utrl,  &zero_utrl,  &bus_cap);  // writes 1024 B — all 32 UTRD slots
self.bus.dma_write_bytes(utmrl, &zero_utmrl, &bus_cap);  // writes  640 B — all 8 UTMRD slots
self.bus.dma_sync_to_device(utrl,  UTRL_RING_BYTES, &bus_cap);  // syncs 1024 B ✓
self.bus.dma_sync_to_device(utmrl, UTMRL_RING_BYTES, &bus_cap); // syncs  640 B ✓
```

The constants are `const` (compile-time), satisfying Rust's requirement for array size expressions. The comment is updated to reflect the full-ring scope.

---

## 3. Task 2 — New Host-Side Tests

**New test function:** `configure_lists_zeroes_all_descriptor_slots`  
**Location:** `kernel/src/drivers/ufshci.rs` — inside `#[cfg(test)] mod tests`

The test is structured into four sub-tests:

### Sub-test A — Sentinel-fill + full-ring zeroing verification

1. Construct `MockUfsBus::new(0x9000_0000)`.
2. Pre-fill UTRL region (1024 B) with `0xAB` and UTMRL region (640 B) with `0xCD`.
3. Mark `dma[UFS_DMA_OFF_UCD]` with `0xEF` as an untouched-area marker.
4. `authorize_ownership` → `enable_controller` → `configure_lists`.
5. **Assert:** all 1024 bytes at `dma[0..1024]` are `0x00`.
6. **Assert:** all 640 bytes at `dma[0x400..0x680]` are `0x00`.
7. **Assert:** `dma[0x800] == 0xEF` — `configure_lists` must not write into the UCD area.

### Sub-test B — Ownership denial: no DMA write without capability

1. Construct controller without calling `authorize_ownership`.
2. Call `configure_lists` directly.
3. **Assert:** returns `Err(OwnershipDenied(Unverified))` or `Err(ControllerDisabled)`.
4. **Assert:** `bus.dma_writes == 0`.

### Sub-test C — Misaligned DMA base rejected at authorization boundary

1. Construct controller with `dma_phys = 0x9000_0001` (1-byte offset breaks 1 KiB UTRL alignment).
2. Call `authorize_ownership` with matching capability.
3. **Assert:** returns `Err(OwnershipDenied(DmaNotProven))` — the ownership layer rejects before `configure_lists` is reachable.
4. **Assert:** `bus.dma_writes == 0`.

> **Note:** The alignment guard fires at `authorize_ownership` (via `dma_arena_valid()`) rather than at `configure_lists`, because the capability binding check runs first. This is correct behavior — the existing `bypass_attempts_fail_closed_with_zero_mmio_and_dma_writes` test already covers the `InvalidAlignment` path in `configure_lists`.

### Sub-test D — Second call after active queues: no additional DMA write

1. Auth + enable + first `configure_lists` → succeeds, records `dma_writes` count.
2. Second `configure_lists` call.
3. **Assert:** returns `Err(OwnershipDenied(OwnedActiveQueues))`.
4. **Assert:** `bus.dma_writes` is unchanged — no additional DMA writes on the blocked path.

---

## 4. Task 3 — DTB PHY Supply Property Extension

**File:** [`kernel/src/mm/dtb.rs`](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs)

### 4.1 Motivation

`vdda-phy-supply` and `vdda-pll-supply` are PHY power-rail properties that appear **only** in the merged DTBO for the Moto G60, never in the base `hanoip.dts`. Their presence can serve as a secondary DTBO-merge signal alongside `phy_has_compat`, useful for future U0-B gate conditions.

### 4.2 Changes

**`DtbUfsInfo` struct** (2 new `bool` fields):
```rust
pub phy_vdda_phy_supply: bool,  // "vdda-phy-supply" on ufsphy_mem@1d87000 node
pub phy_vdda_pll_supply: bool,  // "vdda-pll-supply" on ufsphy_mem@1d87000 node
```

**`NodeFrame` struct** (2 new `bool` fields):
```rust
has_vdda_phy_supply: bool,
has_vdda_pll_supply: bool,
```

**Property parsing loop** (2 new branches in `FDT_PROP` arm):
```rust
} else if prop_name == "vdda-phy-supply" {
    cur.has_vdda_phy_supply = true;
} else if prop_name == "vdda-pll-supply" {
    cur.has_vdda_pll_supply = true;
```

**PHY node arm** (populate into `DtbUfsInfo` after `phy_has_compat`):
```rust
inv.ufs.phy_vdda_phy_supply = frame.has_vdda_phy_supply;
inv.ufs.phy_vdda_pll_supply = frame.has_vdda_pll_supply;
```

### 4.3 Test Extension

`dtb_ufs_base_vs_runtime_dtbo_discovery` extended with:

- **Base DTB assertions:** `!base_inv.ufs.phy_vdda_phy_supply` and `!base_inv.ufs.phy_vdda_pll_supply` — confirming these are absent from the unmodified `hanoip.dts`.
- **Synthetic runtime DTB:** `vdda-phy-supply` and `vdda-pll-supply` added to `ufsphy_mem@1d87000` builder node.
- **Runtime assertions:** `rt_inv.ufs.phy_vdda_phy_supply` and `rt_inv.ufs.phy_vdda_pll_supply` — confirming correct parsing from merged DTBO representation.

---

## 5. Test Results

### 5.1 `ufs_hanoip.rs` driver test suite (pulls in `ufshci.rs` + `dtb.rs`)

```
rustc --edition 2021 --test kernel/src/hal/platform/ufs_hanoip.rs
test result: ok. 32 passed; 0 failed; 0 ignored; finished in 1.76s
```

| Test | Status |
|------|--------|
| `ufshci_controller_init_inquiry_capacity_read_and_write_lock` | ✅ ok |
| `gpt_header_crc32_and_partition_lookup` | ✅ ok |
| `ufshci_2_1_version_gates_utrlcnr_and_uses_is_dbr` | ✅ ok |
| `ownership_decision_matrix_covers_all_fail_closed_and_valid_states` | ✅ ok |
| `bypass_attempts_fail_closed_with_zero_mmio_and_dma_writes` | ✅ ok |
| `compile_time_visibility_locks_prevent_capability_and_mmio_forgery` | ✅ ok |
| **`configure_lists_zeroes_all_descriptor_slots`** (new) | ✅ ok |
| `hanoip_block_device_init_fails_closed_against_abl_and_unowned_states` | ✅ ok |
| `test_ufshci_decoder_and_write_guard` | ✅ ok |
| `u0b_queue_ownership_and_utrlcnr_offset_verification` | ✅ ok |
| `dtb_ufs_base_vs_runtime_dtbo_discovery` (extended) | ✅ ok |
| `test_real_hanoip_dtb_asset_discovery` | ✅ ok |
| `test_real_hanoip_dtb_gicv3_and_timer_resolution` | ✅ ok |
| _…plus 19 more dtb.rs / ufshci.rs tests_ | ✅ ok |

### 5.2 `dtb.rs` standalone test suite

```
rustc --edition 2021 --test kernel/src/mm/dtb.rs
test result: ok. 22 passed; 0 failed; 0 ignored; finished in 0.02s
```

All 22 tests pass, including the extended `dtb_ufs_base_vs_runtime_dtbo_discovery`.

### 5.3 `make check` (aarch64-unknown-none)

```
Running Ind OS kernel & userspace compilation checks...
    Checking aarch64-indk v0.1.0 (/Users/dhan/IndOS/kernel)
    Finished `dev` profile [optimized + debuginfo] target(s) in 0.87s
All targets checked clean.
```

---

## 6. Changed Files

| File | Change | Lines |
|------|--------|-------|
| [`kernel/src/drivers/ufshci.rs`](file:///Users/dhan/IndOS/kernel/src/drivers/ufshci.rs) | Fix `configure_lists()` zeroing; add new test | +149 / −7 |
| [`kernel/src/mm/dtb.rs`](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs) | Add `vdda-phy/pll-supply` fields, parsing, and test assertions | +41 / −0 |

No other files were modified.

---

## 7. Descriptor Allocation Proof

| Ring | Offset | Slots | Slot size | Total |
|------|--------|-------|-----------|-------|
| UTRL | `0x0000` | 32 | 32 B (`UtrdDescriptor`) | **1024 B** |
| UTMRL | `0x0400` | 8 | 80 B (`UtmrdDescriptor`) | **640 B** |
| Combined | — | — | — | **1664 B** |
| Arena | `0x0000`–`0x1FFF` | — | — | **8192 B** (1 × 16 KiB frame, `UFS_DMA_ARENA_SPAN`) |

Remaining arena headroom: 8192 − 1664 = **6528 bytes** for UCD, bounce buffer, and future regions.

---

## 8. Remaining Defects and Blockers

The following are pre-existing limitations, unchanged by this commit:

| Item | Status |
|------|--------|
| Physical U0-B data | Pending — `u0b_handoff_pending.json` still awaiting capture |
| `HanoipClockReset` / `HanoipPower` | Stubs only — no RPMh/SPMI driver |
| QMP UFS PHY driver | Not implemented |
| GICv3 SPI 265 (UFS IRQ) | Not routed |
| `UTRLRSR = 0` quiesce path | Not implemented (safe: queues never submitted to hardware) |
| Production UFS takeover | Gated — `IndOsExclusiveHandoff` capability not issued in production |
| Physical flash writes | Permanently blocked by `INV-UFS-JRN-003` / `Rule N-06` |

---

## 9. Hardware Safety Confirmation

> **No physical device operation was performed.**
>
> This commit contains zero MMIO reads/writes, zero DMA execution, zero SCSI/UPIU/NOP commands, zero controller ownership changes, zero production capability issuance, zero flash writes, and zero slot B modifications.
>
> `UfsReadOnlyWriteGuard` invariant (`INV-UFS-JRN-003`) is intact. `write_block_guarded` continues to return `Err(WriteProtected)` on all code paths. The new `configure_lists_zeroes_all_descriptor_slots` test explicitly asserts `dma_writes == 0` on all denied paths.

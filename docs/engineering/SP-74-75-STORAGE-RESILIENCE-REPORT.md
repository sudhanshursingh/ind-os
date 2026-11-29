# IndOS SP-74 & SP-75 — Moto G60 UFS Storage Bring-Up & Resilience Report

**Target Hardware:** Motorola Moto G60 4G (`hanoip` / Qualcomm SM7150)  
**Repository:** `/Users/dhan/IndOS`  
**Specifications:** [ufs-driver-spec.md](file:///Users/dhan/IndOS/docs/architecture/ufs-driver-spec.md), [ufs-power-loss-resilience-spec.md](file:///Users/dhan/IndOS/docs/architecture/ufs-power-loss-resilience-spec.md)  
**Safety Mandate (`Rule N-06` / `INV-UFS-JRN-003`):** Strictly read-only UFSHCI inspection during RAM boot (`fastboot boot`); zero writes or resets issued to physical UFS flash LUNs.

---

## 1. SP-74 Implementation — Qualcomm `ufshc@1d84000` Hardware Discovery

1. **TTBR1 16 KB `DEVICE_MMIO` Isolation ([kernel/src/verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs)):**
   - Dynamically maps `0x0017_4000..0x0017_8000` (`16 KB`, covering `GCC_UFS_PHY_GDSC @ 0x0017_7004` and `GCC_UFS_PHY_*_CBCR @ 0x0017_7014..0x0017_7094` from `gcc-sm7150.c`) and `0x01D8_4000..0x01D9_8000` (`80 KB`, covering `ufs_mem @ 0x01D8_4000`, `ufsphy_mem @ 0x01D8_7000`, and `ufs_ice @ 0x01D9_0000`) with `PXN | UXN | Device-nGnRnE` without expanding the locked 256 MB allocator window.
2. **Clock-Gated Read-Only Probe ([kernel/src/hal/platform/ufs_hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ufs_hanoip.rs)):**
   - `probe_ufs_and_resilience()` verifies `/soc/ufshc@1d84000` (`IRQ 0x109 = 265`) from the runtime bootloader DTB, inspects `GCC_UFS_PHY_GDSC` (`PWR_ON` bit 31) and `GCC_UFS_PHY_AHB_CBCR` (`CLK_OFF` bit 31) prior to accessing `0x01D8_4000`, and reads JEDEC `UFSHCI` host registers (`CAP`, `VER`, `HCPID`, `HCMID`, `IS`, `IE`, `HCS`, `HCE`, `UTRLBA`, `UTMRLBA`) when AHB is un-gated.

---

## 2. SP-75 Implementation — Write-Guard & IndFS Power-Loss Resilience

1. **Non-Destructive Partition Boundary (`UfsReadOnlyWriteGuard`):**
   - `try_write_lba()` enforces `write_protected = true` on all physical UFS LUN targets (`INV-UFS-JRN-003`), returning `Err("EROFS: Physical UFS LUN writes blocked by Rule N-06 / INV-UFS-JRN-003")` and verifying `physical_writes == 0`.
2. **IndFS WAL & Crash Recovery Verification:**
   - Exercises real `IndFs::format`, WAL `Journal` transactions (`OP_WRITE_BLOCK`), CRC32C tamper injection (`corrupt_byte`), and `Fsck::check_and_recover` crash replay on `.bss`-backed `CRASH_BLOCK_DEVICE` (`INV-FS-001`, `INV-FS-002`, `INV-UFS-JRN-001/002`), recording live counts in `UFS_REPORT`.

---

## 3. Unit Test Verification

- `rustc --edition 2021 --test kernel/src/hal/platform/ufs_hanoip.rs`: **`36 passed; 0 failed`** (`persistent_partition_allowlist_and_lba_translation` and `hanoip_block_device_init_fails_closed_against_abl_and_unowned_states` included)
- `rustc --edition 2021 --test kernel/src/drivers/ufshci.rs`: **`9 passed; 0 failed`** (`quiesce_drains_abl_queues_and_denies_busy_doorbells` and `partition_scoped_rw_write_sync_and_bounds_check` included)
- `python3 ci/verify_persistent_qemu.py`: **`10/10` checks passed**

---

## 4. Persistent Boot Milestone Closure (`2026-11-30`)

**Status:** **CLOSED (Demonstrated on Physical Hardware — Moto G60 `ZD2225QGHM`, Slot A)**

### User-Observed & Accepted Hardware Evidence
- Standalone cold/warm boot from flashed Slot A (`boot_a` + `vendor_boot_a`, `current-slot: a`) reached the IndOS Home screen without boot failure.
- On-device UI displayed `Boot #1` and active `Persistence`.
- Triggered warm reboot returned cleanly to IndOS (`Boot #2`), retained saved configuration changes across the reboot, and remained functional post-reboot.

### Boundary Between Demonstrated Functionality & Separately Remaining Work
- **Physically demonstrated:** Standalone Slot A boot on `hanoip`, live UFSHCI 2.1 ABL queue quiesce, GPT target partition R/W mount, warm reboot state & `boot_count` retention (`Boot #1` -> `Boot #2`).
- **Not yet individually hardware-tested (tracked outside closure without reopening this milestone):** 10-cycle cold power-off soak test on physical hardware, physical power-loss mid-write WAL replay on UFS NAND (verified on `.bss` and QEMU VirtIO), and broader Bible sprint audit.
- **Tracked UI defect resolved in parallel:** Developer Diagnostics screen visibility improvements so UFS status, persistence posture, partition protection allow/deny policy, and write-guard scope render legibly without clipping.

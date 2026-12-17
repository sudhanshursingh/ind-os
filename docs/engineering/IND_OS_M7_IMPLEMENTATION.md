# IND OS — M7 Complete UFS Storage Hardware Integration & Persistent IndFS Implementation

- **Milestone:** `M7 — Complete UFS Storage Hardware Integration & Persistent IndFS`
- **Date:** `2026-12-16`
- **Git Baseline:** `81d3e05` (`main`) + preserved working tree (`M0..M6`, `BT-01`, frozen touch `29e34ad`, UFS protection rules)
- **Primary Targets:** Motorola Moto G60 (`hanoip` / Qualcomm SM7150 `ufshc@1d84000`, `128 GB` class UFS 2.1/3.0 candidate build + non-destructive `fastboot boot`) and QEMU `virt` ARM64 (`VirtIO-BLK` persistent storage + `SimBlockDevice` + live EL0 VFS `Stage 167`)

---

## 1. Root Cause of `"IndFS persistent storage unavailable or full"`

Before M7, attempting to save screenshots or persistent files reported an opaque `"IndFS persistent storage unavailable or full"` across unrelated failures:

1. **Collapsed Error Mapping (`kernel/src/services/screenshot.rs`, `kernel/src/ui/screenshot.rs`):** Every error string returned by `fs::persist::save_named_blob()` was collapsed into `ScreenshotError::StorageFullOrUnavailable`, hiding whether `PERSIST_MOUNT` was unmounted (`ENODEV`), mounted read-only (`EROFS`), out of inodes (`MAX_INODES = 48`), out of data blocks (`ENOSPC`), or encountering an I/O / CRC error (`EIO`).
2. **No ABL Clock / GDSC / Hibernate-Exit Recovery in `kernel/src/hal/platform/ufs_hanoip.rs`:** When ABL left `ufs_phy_gdsc` or `gcc_ufs_phy_*` clocks gated, `ensure_ro_controller_initialized` failed immediately without attempting SM7150 clock/GDSC recovery, `DME_HIBERNATE_EXIT`, or `DME_LINKSTARTUP`.
3. **Hard `1024`-Block (`4 MiB`) Tracked Ceiling & Stale Free Counters (`kernel/src/fs/indfs.rs`):** `INDFS_MAX_TRACKED_BLOCKS = 1024` rejected allocation on larger partitions/disks past block `1024`, `MAX_INODES` was fixed at `48`, `sb.free_blocks` / `sb.free_inodes` drifted during extent/unlink updates, and orphaned `.tmp*` blobs were not reclaimed before failing with `ENOSPC`.
4. **Small Default QEMU Test Disk:** `ci/verify_persistent_qemu.py` provisioned `1 MiB` (`256` 4 KiB blocks), easily exhausted by multi-block uncompressed BMP24/QOI captures without orphan cleanup.

---

## 2. Architecture & Implementation Changes

### A. SM7150 UFSHCI Protocol, Descriptors, Multi-Block DMA & Task Management (`kernel/src/drivers/ufshci.rs`, `kernel/src/hal/platform/ufs_hanoip.rs`)
- **JEDEC UFS Descriptor Parsing & Hardware Capacity Discovery (No Hardcoded `128 GB`):**
  - Added `UFS_DESC_IDN_HEALTH` (`0x09`), `UfsDeviceDescriptor`, `UfsGeometryDescriptor` (`raw_device_bytes()` from `qRawDeviceCapacity` * 512 B), `UfsUnitDescriptor` (`block_size_bytes()`, `total_bytes()`, provisioning), `UfsHealthDescriptor` (`bPreEOLInfo`, `bDeviceLifeTimeEstA/B`), `parse_device_descriptor`, `parse_geometry_descriptor`, `parse_unit_descriptor`, and `parse_health_descriptor`.
  - Added `cdb_read_capacity_16`, `parse_read_capacity_16`, `parse_upiu_sense` (128-byte Response UPIU capture with SCSI Status + Sense Key / ASC / ASCQ decoding), `scsi_read_capacity_16`, `read_capacity_best` (`RC16` -> `RC10` fallback), `dme_link_status`, and `hibernate_exit`.
- **Multi-Block DMA & Task Management Recovery:**
  - Raised `UFS_DMA_BOUNCE_BLOCKS = 3` (`12 KiB` per chunk inside the existing `16 KiB` DMA arena) and implemented `read_blocks_4k` and partition-scoped `write_blocks_4k_scoped` (automatic chunking for `> 3`-block transfers, enforcing partition bounds before touching doorbell registers).
  - Implemented `task_mgmt_request` (`UFS_TM_ABORT_TASK`, `UFS_TM_LUN_RESET`, `UFS_TM_ABORT_TASK_SET`, `UFS_TM_CLEAR_TASK_SET`, `UFS_TM_QUERY_TASK`) via `UTMRL` slot 0 with automatic retry on `Timeout` or `ScsiCheckCondition` in `UfsHanoipBlockDevice`.
- **SM7150 Recovery & Full `LUN 0..=7` GPT Inventory (`kernel/src/hal/platform/ufs_hanoip.rs`):**
  - Added `try_enable_hanoip_ufs_power_and_clocks()`, hibernate-exit / link-startup recovery in `probe_nop()`, and `discover_full_ufs_inventory()` (`UfsFullInventoryReport`, `UfsLunInfo`, `GptPartitionRecord`) validating primary + backup GPT headers, **partition-entry array CRC32** (`hdr.part_array_crc32`), LBA bounds, and `gpt_partitions_have_overlap()` across all ready LUNs (`0..=7`).
  - Strictly preserved `Rule N-06` / `INV-UFS-JRN-003`: all writes remain fail-closed outside allowlisted `indos_persist`, `indos`, `kpan`, `last_parti*`, or read-only mode (`UfsHanoipBlockDevice::new_read_only()`).

### B. SMP-Safe `BlockDevice` Abstraction & `SimBlockDevice` (`kernel/src/fs/block.rs`, `kernel/src/sync/spinlock.rs`, `kernel/src/drivers/virtio_blk.rs`)
- Extended `BlockDevice` with `logical_block_size()`, `is_ready()`, `is_read_only()`, multi-block `read_blocks()` / `write_blocks()`, and unaligned `read_bytes_at()` / `write_bytes_at()`.
- Added `LockRank::Filesystem = 13` and `LockRank::Storage = 14` in `spinlock.rs` (`VIRTIO_BLK_DEVICE`, `UFS_HANOIP_PERSIST_DEVICE`, `PERSIST_MOUNT`) preserving strict acyclic lock order (`Filesystem -> Storage -> FrameAllocator -> HardwareInventory -> Heap`) across SMP cores.
- Implemented `SimBlockDevice` with configurable block count, read-only toggle, read/write/flush error injection, `writes_remaining_before_power_loss`, `partial_write_bytes`, `corrupt_byte()`, and `simulate_reboot()`.

### C. Scalable Persistent `IndFs`, `Fsck`, VFS Syscalls & Root-Cause Diagnostics (`kernel/src/fs/{indfs.rs,fsck.rs,persist.rs}`, `kernel/src/syscall/mod.rs`, `kernel/src/task/scheduler.rs`, `userspace/libindus/src/el0_abi.rs`, `kernel/src/services/screenshot.rs`, `kernel/src/ui/screenshot.rs`)
- Expanded `IndFs` to `MAX_INODES = 64` and `INDFS_MAX_TRACKED_BLOCKS = 65_536` (`256 MiB` CRC32C-tracked per volume via dynamic `Superblock::data_start_block` while keeping `<= 1024`-block volumes 100% layout-compatible), live `recompute_free_counts()`, `mkdir`, `create_file_with_perms`, `append_file`, `rename_file`, `chmod_file`, `stat_file`, `list_entries`, `purge_stale_temp_files`, and PID/permission isolation (`0o600`..`0o755`).
- Upgraded `Fsck::check_and_recover` to validate dynamic journal/data bounds, replay valid committed journal records after power loss, reconcile exact free block/inode counts, and `flush()`.
- Upgraded `fs/persist.rs` with `PersistFailureReason`, `PersistStorageHealth` (`persist_health()`), automatic stale `.tmp*` cleanup on `ENOSPC` retry in `save_named_blob()`, per-process `VFS_FD_TABLE` (`64` slots), `vfs_close_all_for_pid` wired into `scheduler.rs` process exit/kill, and EL0 syscalls `SYS_FS_OPEN`..`SYS_FS_SYNC` (`#28..#37`) bound to `CapType::File(inode)` in `syscall/mod.rs` and `el0_abi.rs`.
- Replaced `StorageFullOrUnavailable` in `ui/screenshot.rs` and `services/screenshot.rs` with explicit `StorageNotMounted`, `StorageReadOnly`, `StorageInodeTableFull`, `StorageOutOfSpace`, and `StorageIoError` (`classify_storage_err()`).

### D. Verification Additions
- **`tools/m7_storage_host_test.rs` *(new)*:** Full host storage & recovery suite (`138` tests including 7 dedicated M7 tests covering 128 GB UFS descriptors, GPT array CRC32/overlap/Hanoip guards, SimBlockDevice faults/power-loss/4-thread SMP stress, `> 1024`-block 32 MiB IndFS `5 MiB` blob I/O, `Fsck` crash recovery, VFS FD/isolation lifecycle, and screenshot error classification).
- **`kernel/src/drivers/ufshci.rs` (`tests::m7_multiblock_descriptors_rc16_and_tm_abort`):** Simulated MMIO/DMA controller verification for 128 GB geometry/unit/health descriptors, `RC16`, 5-block chunked DMA R/W, and `UFS_TM_ABORT_TASK`.
- **`Stage 167` (`user_trap.s` `m7_storage_el0_worker_start..end`, `loader/indbin.rs`, `userspace/runtime.rs`, `verification.rs`, `main.rs`):** Live ARM64 EL0 verification exercising `SYS_FS_OPEN..SYS_FS_SYNC` (`#28..#37`), closed-FD `EBADF`, RO-cap `EPERM`, and cross-process owner `0o600` isolation `EPERM` with zero cap/SHM/FD/zombie leaks.

---

## 3. Files Modified or Added in M7

- **UFS Driver & SM7150 HAL:** `kernel/src/drivers/ufshci.rs`, `kernel/src/hal/platform/ufs_hanoip.rs`
- **Block Layer, Filesystem & Sync:** `kernel/src/fs/block.rs`, `kernel/src/fs/indfs.rs`, `kernel/src/fs/fsck.rs`, `kernel/src/fs/persist.rs`, `kernel/src/drivers/virtio_blk.rs`, `kernel/src/sync/spinlock.rs`
- **Syscalls, Scheduler & Screenshot Diagnostics:** `kernel/src/syscall/mod.rs`, `kernel/src/task/scheduler.rs`, `kernel/src/services/screenshot.rs`, `kernel/src/ui/screenshot.rs`, `userspace/libindus/src/el0_abi.rs`
- **Live EL0 Verification & Host Suite:** `kernel/src/arch/aarch64/user_trap.s`, `kernel/src/loader/{indbin.rs,mod.rs}`, `kernel/src/userspace/runtime.rs`, `kernel/src/verification.rs`, `kernel/src/main.rs`, `tools/m7_storage_host_test.rs` *(new)*
- **Preserved Touch Baseline (`0` lines changed):** `kernel/src/drivers/{geni_spi,ilitek_tddi,touch_controller_core}.rs` (`29e34ad`).

---

## 4. Remaining Limitations & Hardware Honesty Boundary

1. **Physical Moto G60 (`ZD2225QGHM`) UFS Silicon Validation Pending Readback:** `make kernel-hanoip` packaged `target/indos-hanoip-boot.img` (`3,493,888` B, SHA-256 `be1bd66eb41aeacd22c9392200a8ce7447d55f280f1b342c5199522fba983d15`) and non-destructive `fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` completed (`Sending 3412 KB OKAY [0.080s]`, `Booting OKAY [10.218s]`). Because `usb_dwc3` CDC-ACM live serial readback is deferred, physical SM7150 `UFS_FULL_INVENTORY` raw `128 GB` capacity, per-LUN GPT partition dump, and physical UFS persistent screenshot writes require direct on-device Diagnostics visual inspection or ramoops capture and are reported as **UNVERIFIED on silicon**.
2. **Controller Features Deferred Beyond M7:** Polled UTRL completion (vs. GICv3 `SPI 265` interrupt-driven queue), single-slot serialized transfer descriptors, UFSHCI ICE inline encryption (`0x01D9_0000`), and `SDHCI2` removable microSD block R/W remain deferred to Phase 2 (`P1`).

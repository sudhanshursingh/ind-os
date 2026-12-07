# Subsystem Guide: Storage, UFS, VFS & IndFS (`storage`)

- **Purpose:** Concise Level-2 reference for IndK's capability-guarded VFS, `TmpFs`, crash-consistent `IndFS` WAL + `fsck` + `crc32c`, dual-backend `persist.rs` orchestrator, read-only firmware loaders (`vfat_ro`, `ext4_ro`), SM7150 `UFSHCI 2.1` + `ufs_hanoip`, and `SDHCI2`.
- **Scope:** `kernel/src/vfs/*`, `kernel/src/fs/*`, `kernel/src/drivers/{ufshci,ufs_queue_lifecycle,virtio_blk}.rs`, `kernel/src/hal/platform/{ufs_hanoip,sdhci_hanoip}.rs`.
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — PHYSICALLY VALIDATED (Slot A Persistent UFS c98fa6d) & QEMU Stage 160`

## Authoritative Source Files & Key Symbols
- [fs/persist.rs](../../../kernel/src/fs/persist.rs): `boot_init_and_load_on`, `flush_state_on`, `save_named_blob`, `delete_named_blob` (handles all `.db` configs + multi-block IndFS extent blobs).
- [fs/indfs.rs](../../../kernel/src/fs/indfs.rs), [journal.rs](../../../kernel/src/fs/journal.rs), [fsck.rs](../../../kernel/src/fs/fsck.rs), [crc32.rs](../../../kernel/src/fs/crc32.rs): `IndFs`, `Journal`, `Fsck::check_and_recover`, `crc32c`.
- [fs/vfat_ro.rs](../../../kernel/src/fs/vfat_ro.rs), [ext4_ro.rs](../../../kernel/src/fs/ext4_ro.rs): Read-only FAT32 & EXT4 firmware readers (`btfw`, `nvm`, `modem.mdt`).
- [drivers/ufshci.rs](../../../kernel/src/drivers/ufshci.rs) (`3,490` L) & [ufs_queue_lifecycle.rs](../../../kernel/src/drivers/ufs_queue_lifecycle.rs): `SealedExclusiveHandoff`, `QueueLifecycleModel`, `UTRLCNR` gating.
- [hal/platform/ufs_hanoip.rs](../../../kernel/src/hal/platform/ufs_hanoip.rs) (`2,043` L): SM7150 DTBO `vdda-phy`/`vdda-pll`, `UfsReadOnlyWriteGuard` (**GPT allowlist: `indos_persist`, `kpan`, `last_parti*`**).
- [hal/platform/sdhci_hanoip.rs](../../../kernel/src/hal/platform/sdhci_hanoip.rs): `probe_sdhci2` (`0x0880_4000`, uncommitted RO microSD probe).

## Dependencies & Blast Radius
- **Hard Invariant (`Rule N-06` / `INV-UFS-JRN-003`):** Never bypass `UfsReadOnlyWriteGuard` or expand writable GPT partitions without explicit hardware recovery safety review.
- **Dual Backend (`B-05`):** Serialization schema changes in `persist.rs` affect both QEMU `VirtioMmioBlk` (`Stage 160`) and physical Moto G60 Slot A `indos_persist`.

## Tests & Verification
- **Tier 1:** `rustc --edition 2021 --test kernel/src/drivers/ufshci.rs -o /tmp/t_ufs && /tmp/t_ufs` (`9`); `ufs_queue_lifecycle.rs` (`12`); `ufs_hanoip.rs` (`4`); `vfat_ro.rs` (`1`); `ext4_ro.rs` (`1`); `crc32.rs` (`1`); `sdhci_hanoip.rs` (`1`).
- **Tier 2:** `services_host_test.rs` (IndFS multi-block extent recovery).
- **Tier 3:** `python3 ci/verify_persistent_qemu.py` (`10/10` cross-reboot cycle).

## Hardware Status & Known Limitations
- **Physically Closed (`2026-11-30`, `c98fa6d`):** Slot A `boot_a` + `vendor_boot_a` UFS persistence verified across reboot on Moto G60 `ZD2225QGHM`.
- **Known Limitations:** `hanoip_subsystems.rs` (`MATRIX-HW-001`) still labels UFS `ReadOnlyGuarded` (stale); `sdhci_hanoip.rs` and `ext4_ro.rs` await silicon testing; `ufshci.rs` (`3,490` L) is a later decomposition candidate.

## Related Documents
- [SM7150_UFS_HARDWARE_SPEC.md](../../architecture/SM7150_UFS_HARDWARE_SPEC.md)
- [MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md](../../architecture/MOTO_G60_PERSISTENT_DEPLOYMENT_PLAN.md)
- [SP-74-75-STORAGE-RESILIENCE-REPORT.md](../SP-74-75-STORAGE-RESILIENCE-REPORT.md)
- [SP-74-UFS-QUEUE-INIT-REPORT.md](../SP-74-UFS-QUEUE-INIT-REPORT.md)

# IND OS — M2 Acceptance & Verification Results

- **Date:** `2026-12-15`
- **Commit Baseline:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`main` + M0..M2 working tree)
- **Physical Device (`ZD2225QGHM`):** Not connected (`UNVERIFIED` on silicon)

---

## 1. M2 Host Test Suite (`tools/m2_memory_recovery_test.rs`)

Command:
```bash
rustc --edition 2021 --test tools/m2_memory_recovery_test.rs -o /tmp/indos_m2_test && /tmp/indos_m2_test --test-threads=1
```
Result: **PASS — `43 passed; 0 failed; 0 ignored`** (`0.14s`).

- Includes:
  - `m2_01_heap_arbitrary_alignment_coalescing_and_error_resilience` (`16 B .. 16 KiB` align, backtag coalescing to `0 B`, `DoubleFree`, `InvalidPointer`, ZST)
  - `m2_02_heap_discontiguous_multi_region_growth_ceiling_and_random_stress` (`> 1 MiB` discontiguous growth, ceiling exhaustion, `1,200` random mixed-align cycles, rank-inversion guard)
  - `m2_03_frame_ownership_refcounts_and_slab_reclamation` (`FrameOwner`, refcount `1->2->1->0`, `try_free_frame`, `76x4K` slab >16-page growth & empty-page reclaim to baseline)
  - `m2_04_tlb_encodings_bbm_and_page_table_teardown` (`TLBI` 44-bit mask, `bbm_replace_pte`, 4K+2M teardown, 16K `permanent_static` refusal + 32M teardown, `0` leaked tables)
  - `m2_05_address_space_lifecycle_reap_queue_and_shared_vs_private` (`Created/Active/Retired/Reclaimed`, active refusal, `Drop -> REAP_QUEUE`, `shared_frames` preserved vs `allocated_frames` reclaimed)
  - `m2_06_indbin_hardening_and_mid_load_rollback` (all 5 `target/el0/*.indbin` headers, zero/corrupt checksum, null-trap, misaligned segment, bad/unaligned entry, `MAX_USER_STACK_SIZE`, text/data/stack overlaps, mid-load OOM rollback with `0` leaked frames/tables)
  - `m2_07_sustained_1000_cycle_address_space_and_indbin_endurance` (`1,000` consecutive `new_alloc_asid + load_indbin + activate + destroy` returning ASIDs, slab slots, 4K tables, and free frames to exact baseline)
  - Plus `36` embedded `crc32`, `frame`, `layout`/`dtb`, `page_table`, and `tlb` module unit tests.

---

## 2. QEMU `virt` Runtime Matrix

Images built cleanly via `make kernel` (packaging all 5 CRC32C-signed EL0 `.indbin` binaries via `tools/build_el0_userspace.py`) and booted in `docker-qemu` (`--timeout 15`):

| Machine Configuration | Boot Status | Observed M2 / Kernel / EL0 Markers |
| :--- | :---: | :--- |
| `virt,gic-version=2` (`entry_el=1`, `/tmp/indos_m2_gicv2.log`) | **PASS** *(timeout 15s idle)* | `[VERIFY:M2_HEAP_RECOVERY_OK]`, `[VERIFY:M2_SLAB_OWNER_OK]`, `[VERIFY:M2_ASPACE_LIFECYCLE_OK]`, `[VERIFY:M2_INDBIN_HARDENED_OK]`, `Hello from Ind OS User Mode (EL0)!`, `[VERIFY:USER_EL0_OK]`, `[STAGE:88_SMP_IPI_MESSAGING]`, `[STAGE:156_G10_INTERNAL_MODELS_PASS]` |
| `virt,gic-version=3` (`entry_el=1`, `pfr0_gic=1`, `/tmp/indos_m2_gicv3_el1.log`) | **PASS** *(timeout 15s idle)* | Same full M2, EL0, IRQ 48, and Stage 156 markers + `ICC_SRE_EL1.SRE=1` + `QEMU GICv3 NS Group 1 + 100 Hz PPI 30 timer IRQs active` |
| `virt,gic-version=3,virtualization=on` (`entry_el=2 -> 1`, `/tmp/indos_m2_gicv3_el2.log`) | **PASS** *(timeout 15s idle)* | Same full M2, EL0, IRQ 48, and Stage 156 markers + `EL2 SRE\|ENABLE -> ICC_SRE_EL1.SRE=1` |

---

## 3. Build, CI & Regression Verification Ledger

| Check / Suite | Outcome | Observed Counts / Notes |
| :--- | :---: | :--- |
| `make check` | **PASS** | `aarch64-indk` (`qemu` + `hanoip_hw`), `devmgr`, `testsuite` all clean |
| `make perf-check` | **PASS** | Static `INV-COMP-002` scan + `SP-67` (`3/3`) + `userspace/ux` `aarch64-unknown-none` check |
| `python3 ci/verify_dual_granule.py` | **PASS** | Geometry specs + dual-target generic ARM64 & `hanoip` builds verified |
| `python3 ci/verify_dual_granule_qemu.py` | **PARTIAL (timeout 124)** | Steps `[1/4]..[3/4]` built (`indk`, `hanoip-boot.img`, `mmudiag.img`); `[4/4]` exited `124` at timeout in idle loop |
| `make kernel-hanoip` | **PASS (`UNVERIFIED` on silicon)** | `target/indos-hanoip-boot.img` (`3,559,424 B`, SHA-256 `67eed1f03f2e33c6673995041e1b5894f60279800668760abfabaada42dc0f52`); `target/indos-hanoip-boot-v3.img` (`3,215,360 B`, SHA-256 `e41c030dc8857d80e05ec32b691a845ff2e959488fad998443fb0d18e49dd17e`); `target/indos-hanoip-vendor_boot.img` (`348,160 B`, SHA-256 `ce5bd85a9bf665b8ac3e24830f70df9da735b6a68de73bf3b7df27a911e39e77`) |
| `tools/m2_memory_recovery_test.rs` | **PASS** | `43 passed; 0 failed` |
| `tools/bt01_obex_transfer_test.rs` | **PASS** | `73 passed; 0 failed` |
| `tools/services_host_test.rs --test-threads=1` | **PASS** | `88 passed; 0 failed` |
| `tools/security_spine_ui_test.rs` | **PASS** | `61 passed; 0 failed` |
| `tools/m1e_cpu_errata_host_test.rs` | **PASS** | `4 passed; 0 failed` |
| `tools/m1d_gic_sre_host_test.rs` | **PASS** | `9 passed; 0 failed` |
| `tools/m1c_sync_host_test.rs --test-threads=1` | **PASS** | `6 passed; 0 failed` |
| `tools/exception_context_host_test.rs --test-threads=1` (`INDK_PLATFORM=qemu`) | **PASS** | `8 passed; 0 failed` |
| `tools/m1b_panic_ramoops_test.rs --test-threads=1` (`INDK_PLATFORM=qemu`) | **PASS** | `6 passed; 0 failed` |
| `tools/diagnostics_host_test.rs --test-threads=1` (`INDK_PLATFORM=qemu`) | **PASS** | `13 passed; 0 failed` |
| `tools/emulator_ui_test.rs` | **FAIL (pre-existing UI)** | `153 passed; 2 failed` (`ux01_press_feedback_drag_cancel_and_dirty_rect_exactness`, `in_shell_03_p2_dirty_region_parity_and_snapshot_footprint`); `0` lines in `kernel/src/ui/` changed by M2 |
| Frozen Touch (`29e34ad`) & UFS (`ufs_hanoip.rs` vs `HEAD`) | **PASS (`0` diff lines)** | Preserved intact |

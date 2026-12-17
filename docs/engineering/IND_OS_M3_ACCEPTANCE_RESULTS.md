# IND OS — M3 Acceptance & Verification Results

- **Verification Date:** `2026-12-15`
- **Git Baseline:** `81d3e05` (`main`, post-`EAO-02`) + M0..M3 + BT-01 working tree (`292` status entries at check time)
- **Hardware Status:** **Moto G60 (`ZD2225QGHM`) `UNVERIFIED` (physical device disconnected)**; all M3 runtime proofs below reflect **Host** and **QEMU `virt`** (`512M`, `1G`, `2G`, `4G`, `6G` across `GICv2`, `GICv3 EL1`, `GICv3 EL2`) execution after final kernel edits. **`128 GB` internal UFS storage is excluded from M3 (`ufs_hanoip.rs` unchanged).**

---

## 1. Host & Cross-Compilation Verification Matrix

All checks below ran after the final M3 code edit and exited with code `0` and zero test failures:

| Suite / Gate | Command | Result | Scope & Key Evidence |
| :--- | :--- | :---: | :--- |
| Dual-target compilation | `make check` | **PASS (`0` warnings)** | `kernel` (`aarch64-unknown-none`), `kernel` (`--features hanoip_hw`), `userspace/devmgr`, `userspace/testsuite` clean. |
| Zero-heap compositor / perf CI | `make perf-check` | **PASS (`3/3`)** | Static `INV-COMP-002` scan + `perf_budget::tests` (`3/3`) + `userspace/ux` ARM64 check. |
| Dual-granule architecture CI | `python3 ci/verify_dual_granule.py` | **PASS** | `TCR_EL1` (`16-bit`/`8-bit` ASID), ARM/Qualcomm MIDRs, `16K`/`4K` table geometry, cross-granule, and both `aarch64` builds. |
| **M3 Scalability Host Suite** | `rustc --edition 2021 --test tools/m3_memory_scalability_test.rs -o /tmp/indos_m3_test && /tmp/indos_m3_test --test-threads=1` | **PASS (`95/95`)** | Synthetic 6 GiB multi-zone SM7150 plan + exact `MemoryAccounting`, all `16` discontiguous zones (`m3_07`) + overflow/exhaustion boundary handling, high-PA (`>4 GiB`) Zone 1/15 alloc/free, `4,500` cross-zone 4 KiB subframes + 16K pinning, dynamic slab scaling (`>45` pages + reclaim), `u16` refcount lifecycle + `DoubleFree` + `RefcountOverflow`, cross-process CoW fork/isolation/zero-copy upgrade/OOM rollback, `350` 8-bit sequential ASID cycles + `4` pinned live ASIDs across rollover + `255` saturation + `16-bit` mode, unlocked pressure reclaimers + OOM immunity (`PID <= 1`, `Realtime`, explicit service PID). |
| M2 Memory Recovery Suite | `rustc --edition 2021 --test tools/m2_memory_recovery_test.rs -o /tmp/indos_m2_test && /tmp/indos_m2_test --test-threads=1` | **PASS (`44/44`)** | Arbitrary alignment, discontiguous multi-region heap, `FrameOwner`, TLB/BBM, `REAP_QUEUE`, hardened `INDBIN`, `1,000`-cycle endurance. |
| M0-D Diagnostics | `INDK_PLATFORM=qemu-virt rustc --edition 2021 --test tools/diagnostics_host_test.rs` | **PASS (`13/13`)** | Non-blocking diagnostic ring buffer & emergency record routing. |
| M1-A Exception Context | `INDK_PLATFORM=qemu-virt rustc --edition 2021 --test tools/exception_context_host_test.rs` | **PASS (`8/8`)** | Register preservation (`x0..x30`, `SP`, `ELR`, `SPSR`, `ESR`, `FAR`). |
| M1-B Panic & Ramoops | `INDK_PLATFORM=qemu-virt rustc --edition 2021 --test tools/m1b_panic_ramoops_test.rs` | **PASS (`6/6`)** | DTB bounds checks, interrupt masking, persistent crash record recovery. |
| M1-C IRQ-Safe Sync | `rustc --edition 2021 --test tools/m1c_sync_host_test.rs` | **PASS (`6/6`)** | `lock_irqsave()` DAIF preservation and lock-rank DAG verification. |
| M1-D GIC SRE | `rustc --edition 2021 --test tools/m1d_gic_sre_host_test.rs` | **PASS (`9/9`)** | GICv3 system-register accessibility and SRE state checks. |
| M1-E CPU Errata | `rustc --edition 2021 --test tools/m1e_cpu_errata_host_test.rs` | **PASS (`4/4`)** | ARM A55/A76 & Kryo 470 MIDR/REVIDR errata classification. |
| Core Services | `rustc --edition 2021 --test tools/services_host_test.rs --test-threads=1` | **PASS (`88/88`)** | Telephony fix & fail-closed OS service contracts. |
| BT-01 OPP / OBEX | `rustc --edition 2021 --test tools/bt01_obex_transfer_test.rs --test-threads=1` | **PASS (`73/73`)** | OPP/OBEX state machine, chunked transfer, security sanitization. |
| Security Spine & UI | `rustc --edition 2021 --test tools/security_spine_ui_test.rs --test-threads=1` | **PASS (`61/61`)** | Capability/policy/audit/consent integration in UI spine. |

---

## 2. Live QEMU `virt` Memory Capacity Scaling (`1G`, `2G`, `4G`, `6G` & `GIC` Matrix)

Executed via `make kernel` + `./tools/run_qemu.sh --mem <size> --machine <spec>`:

| QEMU Config | Machine Spec | Installed / Discovered | Reserved / No-Map | Kernel / Meta (KiB) | Allocatable / Free Init (KiB) | Total / Reserved / Free 16K Frames | `>4 GiB` PA R/W Proof & Status |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| **`--mem 1G`** | `virt,gic-version=2` | `1024 MB` (`1,048,576 KiB`) | `0` / `0 KiB` | `3,696` / `1,040` | `1,042,304` / `1,042,304` | `65,536` / `392` / `65,144` | All Category G/H markers + `Stage 161` + `Entering runtime` (**PASS**) |
| **`--mem 2G`** | `virt,gic-version=2` | `2048 MB` (`2,097,152 KiB`) | `0` / `0 KiB` | `3,696` / `2,064` | `2,089,856` / `2,089,856` | *(scaled cleanly)* | All Category G/H markers + `Stage 161` + `Entering runtime` (**PASS**) |
| **`--mem 4G`** | `virt,gic-version=2` | `4096 MB` (`4,194,304 KiB`) | `0` / `0 KiB` | `3,696` / `4,128` | `4,184,944` / `4,184,944` | *(scaled cleanly)* | **`[VERIFY:M3_HIGH_PA_64BIT_OK]` `0x100000000` TTBR1 RW** + `Stage 161` (**PASS**) |
| **`--mem 6G`** | `virt,gic-version=2` | `6144 MB` (`6,291,456 KiB`) | `0` / `0 KiB` | `3,696` / `6,192` | `6,280,032` / `6,280,032` | `393,216` / `714` / `392,502` | **`[VERIFY:M3_HIGH_PA_64BIT_OK]` `0x100000000` TTBR1 RW** + `Stage 161` (**PASS**) |
| **`--mem 6G`** | `virt,gic-version=3` | `6144 MB` (`6,291,456 KiB`) | `0` / `0 KiB` | `3,696` / `6,192` | `6,280,032` / `6,280,032` | `393,216` / `714` / `392,502` | **`[VERIFY:M3_HIGH_PA_64BIT_OK]`** + `Stage 161` + `Entering runtime` (**PASS**) |
| **`--mem 6G`** | `virt,gic-version=3,virtualization=on` | `6144 MB` (`6,291,456 KiB`) | `0` / `0 KiB` | `3,696` / `6,192` | `6,280,032` / `6,280,032` | `393,216` / `714` / `392,502` | **`[VERIFY:M3_HIGH_PA_64BIT_OK]`** + `Stage 161` + `Entering runtime` (**PASS**) |

### Key Hardware MMU Behavior Verified Live Under QEMU
- **Real `1G`..`6G` Discovery & Direct-Map Collision Resolution:** Booting QEMU `--mem 1G` surfaced hardcoded direct-map scratch test VAs (`0xFFFF_8000_6xxx..7xxx`) overlapping real `1G+` RAM; relocating scratch VAs to `0xFFFF_9000_0xxx_xxxx` enabled clean scaling through `6 GiB` (`0x4000_0000 .. 0x1_C000_0000`, `393,216` frames) with zero regression on M1/M2/M3/EL0 suites.
- **Real EL0 Write Permission Fault CoW (`[VERIFY:M3_COW_EL0_OK]`):** `m3_cow_worker` parent & child both loaded via `INDBIN`, shared `USER_COW` data page at `0x0041_0000` (`refcount_4k >= 2`), parent write triggered real AArch64 EL0 Data Abort (`EC=0x24`, `WnR=1`, `DFSC=0x0F`), kernel allocated private copy + remapped RW + `ERET` re-executed `STR` cleanly while child still observed unmodified `0x4433_2211`; after parent teardown (`refcount == 1`), child write upgraded in-place with zero copy; total free frames returned identically to baseline.
- **320-Cycle 8-bit ASID Rollover (`[VERIFY:M3_ASID_ROLLOVER_OK]`):** `4` live `AddressSpace`s kept pinned while `320` sequential `AddressSpace`s cycled in 8-bit ASID mode, forcing generation rollover and global `TLBI` with `0` collisions against live ASIDs.
- **`BOOTSTRAP_TTBR0_ROOT` Fix Verified Across Stage 153:** Capturing initial boot identity `TTBR0_EL1` root prevented null-`TTBR0_EL1` Level-0 Translation Faults on low-addressed kernel `Write` vtables during temporary address-space teardown.

---

## 3. Moto G60 (`hanoip`) Candidate Build & Protected Baselines

- **Build Command:** `make kernel-hanoip` — **PASS** (`DRAM GEOMETRY VALIDATION PASSED`, Kernel load `0x8008_0000`, `2,785,280` B; DTB `0x81F0_0000`, `343,054` B).
- **Candidate Images:**
  - `target/indos-hanoip-boot.img`: `3,133,440` B, SHA-256 `e4145aa7ca9c8cb2e1ea6e0e9edd0966bce419537b706c4fbb1ddc72b3822ebc`
  - `target/indos-hanoip-boot-v3.img`: `2,789,376` B, SHA-256 `8a650c758457af1f82156b931d6cd1172e140121c3a320da0b8eef2bcef40cb4`
  - `target/indos-hanoip-vendor_boot.img`: `348,160` B, SHA-256 `ce5bd85a9bf665b8ac3e24830f70df9da735b6a68de73bf3b7df27a911e39e77`
- **Frozen Baselines Verified Unchanged:**
  - `git diff 29e34ad -- kernel/src/drivers/geni_spi.rs kernel/src/drivers/ilitek_tddi.rs kernel/src/drivers/touch_controller_core.rs`: **empty (`0` lines)**
  - `git diff c98fa6d -- kernel/src/drivers/ufs_hanoip.rs`: **empty (`0` lines)**
- **Physical Device & Storage Boundary Status:** **6 GB Moto G60 (`ZD2225QGHM`) silicon RAM runtime remains `UNVERIFIED`** (device not attached). **`128 GB` UFS storage capacity/utilization is intentionally outside M3** and reserved for its own UFS milestone.

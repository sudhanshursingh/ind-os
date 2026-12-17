# IND OS — Foundation Recovery Plan (Review 2 Refined)

- **Baseline Date:** `2026-12-12`
- **Git Commit:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`81d3e05`)
- **Working-Tree Baseline:** Pre-audit working tree (`56` `kernel/` files, `tools/emulator_ui_test.rs`, docs/evidence deltas) preserved intact; **0 source changes** made during planning/review refinement.
- **Companion Documents:**
  - [IND_OS_P0_DEFECT_REGISTER.md](file:///Users/dhan/IndOS/IND_OS_P0_DEFECT_REGISTER.md)
  - [IND_OS_ARCHITECTURE_DECISIONS.md](file:///Users/dhan/IndOS/IND_OS_ARCHITECTURE_DECISIONS.md)
  - [IND_OS_DEPENDENCY_GRAPH.md](file:///Users/dhan/IndOS/IND_OS_DEPENDENCY_GRAPH.md)
  - [IND_OS_IPC_ABI_SPECIFICATION.md](file:///Users/dhan/IndOS/IND_OS_IPC_ABI_SPECIFICATION.md)
  - [IND_OS_ACCEPTANCE_TEST_PLAN.md](file:///Users/dhan/IndOS/IND_OS_ACCEPTANCE_TEST_PLAN.md)
  - [IND_OS_PERFORMANCE_BASELINE.md](file:///Users/dhan/IndOS/IND_OS_PERFORMANCE_BASELINE.md)

---

## 1. Memory Management & Address-Space Lifecycle Design

Target modules: [`kernel/src/mm/`](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs), [`kernel/src/task/manager.rs`](file:///Users/dhan/IndOS/kernel/src/task/manager.rs), [`kernel/src/arch/aarch64/errata.rs`](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/errata.rs).

### 1.1 Six-Way Physical Memory Taxonomy & Bootstrap Allocator (`M3`)
Before allocating dynamic metadata for multi-gigabyte DRAM, [`kernel/src/mm/layout.rs`](file:///Users/dhan/IndOS/kernel/src/mm/layout.rs) & [`kernel/src/mm/frame.rs`](file:///Users/dhan/IndOS/kernel/src/mm/frame.rs) MUST classify every byte unambiguously:

| Memory Class | Definition | Allocatable? | Direct-Mapped in `TTBR1`? |
| :--- | :--- | :---: | :--- |
| **1. Nominal Physical DRAM** | Vendor advertised capacity (`6 GiB` LPDDR4X on `hanoip`). **Never assumed directly usable.** | No | Only validated subranges |
| **2. DTB-Described RAM** | Exact `(base, size)` banks reported by `/memory` nodes in validated DTB (`dtb.rs`). | Not until filtered | Yes, except holes |
| **3. Reserved Memory** | Non-`no-map` `/reserved-memory` regions (`cont_splash_region`, `ramoops`, `adsp`/shared pools). | **No** | Mapped matching hardware attribute (`Normal-WB` or `Normal-NC` for `FB`/`ramoops` — zero WB/NC aliasing!) |
| **4. No-Map Regions** | `/reserved-memory` with `no-map` (`hyp_region`, TZ/MBA/MSS) + `/memreserve/`. | **No** | **Strictly excluded** from `TTBR1` direct map & `32 MiB` block splits |
| **5. Kernel-Reserved Memory** | Kernel `.text`/`.rodata`/`.data`/`.bss`, DTB copy, bootstrap bump arena, dynamic zone bitmaps & refcount tables. | **No** | Yes (`W^X`: RX / RO / RW-NX in `TTBR1`) |
| **6. Actually Allocatable Memory** | `DTB-Described − (Reserved ∪ No-Map ∪ Kernel-Reserved)` tracked in `MemZone` bitmaps. | **Yes** | Yes (`PHYS_DIRECT_MAP` across 512 GiB `TTBR1` span) |

**Two-Stage Bootstrap Sequence:**
1. **Stage A (Bootstrap Bump Allocator):** Carve a small verified contiguous scratch window from the earliest safe non-reserved bank (`<= 256 MiB`, already mapped during early boot) to allocate `MemZone` bitmaps (`1 bit / 16 KiB` = `48 KiB / GiB`) and per-4K `RefCountEntry` tables (`u16 + flags = 4 B / 4 KiB` = `1 MiB / GiB`, ~`6 MiB` total for `6 GiB`). Mark the carved range as **Kernel-Reserved** in the zone bitmap before enabling zone allocations.
2. **Stage B (Dynamic Multi-Zone Allocator):** Manage up to `MAX_MEMORY_ZONES = 16` zones (`lock_irqsave()`), decoupling **4 KiB user/table subframes** (splitting `16 KiB` frames into tracked `4 x 4 KiB` buddies/subframes without the `MAX_SLAB_FRAMES = 64` ceiling) from small kernel object slabs (`32..2048 B`), and enabling `PRESSURE_MANAGER` (`25%` warn, `10%` crit) -> `OOM_KILLER` (`2%`) callbacks.

### 1.2 Frame Ownership Rules
| Frame / Allocation Class | Owner | Reclaim / Free Rule |
| :--- | :--- | :--- |
| **`16 KiB` Kernel Frame** | Single owning kernel subsystem (`heap` chunk, kernel stack, `MMIO` scratch) | Owned exclusively (`ref = 1`); freed immediately to `MemZone` after `TTBR1` unmap + `tlbi` (`M2`). |
| **`4 KiB` Userspace Frame** | Sub-frame refcount table (`u16 refcount`) | Private map sets `ref = 1`; CoW shares increment `ref`; unmap/teardown decrements **only after TLBI**, returning 4K slot when `0` (and coalescing full 16K frame back to zone when all `4/4` sub-slots reach `0`). |
| **Page-Table Frame (`4K` / `16K`)** | Owning `AddressSpace` / kernel root | Cannot be freed until parent PDE is cleared + BBM/TLBI completed **and** `AddressSpace` is retired cleanly (`active_cpu_mask == 0`). |
| **Shared Memory (`SHM`)** | Kernel `ShmObject` referenced by `CapType::MemoryRegion` | Stays alive while `ShmObject.refcount > 0` OR any active `SYS_SHM_MAP` user mapping exists; revocation triggers CDT unmap + TLBI before `refcount` decrement. |
| **DMA Buffer** | Kernel `DMA_BROKER` (`DmaWindow`) | Marked `PINNED` (`pin_count > 0`): **exempt** from CoW/OOM/page-out; cannot be unpinned or freed until DMA engine/SMMU stream is stopped/quiesced. |
| **Small-Object Slab (`32..2048 B`)** | Kernel `SLAB_ALLOCATOR` | Objects returned to slab freelist; completely empty `16 KiB` slab pages released cleanly when `page_count > 0` (`slab.rs:189` `> 1` cap removed). |

### 1.3 Central TLB Encoding, Barriers & Safe Address-Space Retirement (`ADR-R09`)
1. **Verified Regime ([page_table.rs:1627-1650](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs#L1627-L1650)):** `TCR_EL1.T0SZ = 16`, `T1SZ = 16` -> **48-bit lower & upper VAs**.
2. **Central `mm/tlb.rs` Helper Matrix:**

| Instruction | Scope | Exact ARMv8 `Xt` Operand Encoding | Barrier Sequence |
| :--- | :--- | :--- | :--- |
| `TLBI VAAE1IS, Xt` | All-ASID kernel/shared page (`TTBR1` `0xFFFF_...`) | `((va as u64) >> 12) & 0x0000_0FFF_FFFF_FFFF` (`VA[55:12]`, strict **44-bit mask** clearing `[63:44]` `TTL`/`RES0`) | `dsb ishst` -> `tlbi` (+ errata repeat) -> `dsb ish` -> `isb` |
| `TLBI VAE1IS, Xt` | Scoped `(ASID, VA)` user page (`TTBR0`) | `((asid as u64) << 48) \| (((va as u64) >> 12) & 0x0000_0FFF_FFFF_FFFF)` | Same IS BBM barrier sequence |
| `TLBI ASIDE1IS, Xt` | Entire user `ASID` | `(asid as u64) << 48` | `dsb ish` -> `tlbi` -> `dsb ish` -> `isb` |
| `TLBI VMALLE1IS` | Full EL1/EL0 broadcast (ASID rollover only) | Zero operand | `dsb ish` -> `tlbi` -> `dsb ish` -> `isb` |

3. **Safe Address-Space Retirement Protocol (No Unsafe Unconditional `Drop` on Live Spaces):**
   - **Active CPU Tracking:** `AddressSpace` embeds `active_cpu_mask: AtomicU8` (bit `k` set on `activate()` into CPU `k`'s `TTBR0_EL1`, cleared when CPU `k` switches `TTBR0_EL1` to `IDLE_TTBR0` or next process).
   - **Switch-Away Before Destroy:** Deleting/exiting a process transitions `AddressSpace::state` -> `Retiring`, strips process from runqueues, switches any local CPU currently using it to `IDLE_TTBR0` (`dsb ish; msr ttbr0_el1, ...; isb`), and sends a `TlbSync` SGI if any remote bit in `active_cpu_mask` is set.
   - **Lock-Free Remote Wait / Deferred Reaping:** Caller **NEVER waits for remote CPU acks or `active_cpu_mask == 0` while holding `FRAME_ALLOCATOR`, `SLAB_ALLOCATOR`, or `SCHEDULER` spinlocks**. If `active_cpu_mask != 0` when `Drop` runs (e.g., error cleanup or asynchronous kill), the retiring `AddressSpace` is pushed to `REAP_QUEUE`, an IPI notifies active peers to switch away + acknowledge, and the reaper drains `REAP_QUEUE` ONLY once `active_cpu_mask == 0` and remote TLB completion ack arrives -> tears down L0..L3 tables (`2M` blocks included), decrements frame refcounts, frees tables, and releases the `(asid, gen)` slot cleanly.
4. **ASID Rollover Coordination:** On ASID exhaustion -> lock `ASID_ALLOCATOR` briefly only to mark `rollover_in_progress`, snapshot live CPUs' active ASIDs via lock-free `PerCpu::active_asid` atomics -> **drop spinlock** -> issue `TLBI VMALLE1IS` + `TlbRolloverSync` IPI & await remote ack bitmask -> re-acquire `ASID_ALLOCATOR`, bump `generation`, clear dead bitmap bits (preserving currently active ASIDs), and allocate fresh `(asid, generation)`.

---

## 2. Executable Recovery Milestones (Granular Splits `M0-A` .. `M9-D`)

### Phase M0 — Baseline, Telephony Fix & Diagnostic Verification (`P0`)

| Milestone | Objective & Scope | Key Source / Doc Targets | Independent Verification Gate |
| :--- | :--- | :--- | :--- |
| **`M0-A`** | **Git, Build & Baseline Verification:** Confirm clean `make check`, `make perf-check`, `verify_dual_granule.py`, zero diff on frozen `29e34ad` touch drivers, and baseline commit/tree state. | `Makefile`, `ci/` | `make check`, `make perf-check`, `153/153` workspace, `155/155` `emulator_ui_test`, `61/61` `security_spine_ui_test`, `0 B` touch diff. |
| **`M0-B`** | **Telephony Failure Investigation & Fix (`DEF-P0-17`):** Audit RIL/UI call semantics in [`telephony.rs`](file:///Users/dhan/IndOS/kernel/src/services/telephony.rs), separating `can_hangup` (`Dialing \| Active \| Held`) from explicit `Dialing` mute contract, and verify fix. | `kernel/src/services/telephony.rs` | `87/87` `services_host_test` (`dialing_hangup_succeeds` + explicit `Dialing` mute test). |
| **`M0-C`** | **Existing Moto G60 Image Physical Verify:** Non-destructive `fastboot boot target/indos-hanoip-boot.img` checking full `1080x2460` edges/corners, Quick Panel swipe, brightness stability (`>3 s`), and recording **actual `detected_hw_hz`** (`60`/`90`/`120 Hz`). | Existing image (`display_panel.rs` inspection only if residual fault reproduced) | `HW-G0` visual/touch checklist + documented observed `detected_hw_hz`. |
| **`M0-D`** | **Diagnostic Fallback Hierarchy & USB CDC-ACM Feasibility:** Establish **ordered fallback hierarchy (`1. ramoops ring -> 2. UFS indos_persist/kpan crash log -> 3. Emergency FB banner + ABL/fastboot logs -> 4. Live USB DWC3 CDC-ACM`)** and test USB CDC-ACM enumeration independently (`usb_dwc3.rs`, `logger.rs`). **USB CDC-ACM failure MUST NOT block `M1`–`M3`.** | `kernel/src/drivers/usb_dwc3.rs`, `kernel/src/hal/platform/ramoops.rs`, `kernel/src/logger.rs` | Verified `ramoops` + FB fallback capture on reboot; separate USB host enumeration check (`/dev/cu.usbmodem*`). |

### Phase M1 — Hardware-Safe Core Hardening (`P0`)

| Milestone | Objective & Scope | Exact Technical Deliverable | Independent Verification Gate |
| :--- | :--- | :--- | :--- |
| **`M1-A`** | **Exception Register Preservation (`DEF-P0-01`)** | Save pre-trap `x0`/`x1` onto exception stack inside vector stub **before** writing `exception_id`/`elr_el1`; verify `exceptions.s:186` exit restore symmetry. | `ExceptionContext` canary unit check (`regs[0..29]` exact match on trap). |
| **`M1-B`** | **Panic & `ramoops` Reliability (`DEF-P0-12`)** | Bounds/alignment check `x0` DTB pointer in `boot.s:144`; wire `panic_exception` (`panic.rs:253`) to `ramoops::record_panic` + `dc cvac` clean + `DAIF` mask. | Fault-injection test proving `PC`/`ESR`/`FAR`/vector ID persist in `ramoops` across warm reset. |
| **`M1-C`** | **IRQ-Safe Synchronization & Lock Hierarchy (`DEF-P0-02`)** | Publish formal **Lock Ordering Specification** (`PROCESS_MGR < SCHEDULER < ENDPOINT < CAP_CDT < FRAME_ALLOC < SLAB_ALLOC < LOGGER/RAMOOPS`); audit all locks; convert strictly IRQ-shared locks to typed `IrqSpinlock<T>` (consolidating `handle_lower_el_irq` to 1 lock); leave non-IRQ locks as sleepable/standard locks where appropriate. | Runtime lock-rank & `DAIF.I == 1` check under `10,000`-IRQ stress soak. |
| **`M1-D`** | **GIC System-Register Accessibility (`DEF-P0-18`)** | Inspect `CurrentEL`, EL2 `ID_AA64PFR0_EL1.GIC`, EL3/EL2 `ICC_SRE_EL2` (`SRE \| Enable`) write + fault-safe readback, and `ICC_SRE_EL1.SRE` readback on `hanoip` and QEMU (`gic-version=2` AND `gic-version=3`). | Boot telemetry showing exact pre/post `ICC_SRE_EL2` & `ICC_SRE_EL1` values without synchronous trap. |
| **`M1-E`** | **Processor Errata Identification & Proofs (`DEF-P0-18`)** | Read and log `MIDR_EL1`/`REVIDR_EL1`/`AIDR_EL1` on `ZD2225QGHM` Cores `0..7`; verify `check_cortex_a76_1286807` (`Gold`) and establish evidence-backed policy for `check_cortex_a55_2441007` (`Silver 0x51/0x805` currently `false` at `errata.rs:25` pending vendor confirmation vs conservative workaround). | `errata.rs` `MIDR`/`REVIDR` matrix unit tests + logged silicon IDs from `hanoip`. |

### Phase M2 — Heap, Central TLBI & Single-Core Lifecycle (`P0`/`P1`)
- **Scope (`DEF-P0-03`, `DEF-P0-06` bounds/checksum, `DEF-P0-08`, `DEF-P0-10`):** Fix `heap.rs:80` arbitrary alignment + discontiguous `16 KiB` chunk expansion; implement central `mm/tlb.rs` (`44-bit` `[43:0]` mask, BBM barriers, `unmap_user` unmap-before-free); track `active_cpu_mask` & switch-away on `AddressSpace` before destroy (no unsafe live `Drop`, kernel text removed from `TTBR0`); `PageTableManager4K::teardown` 2 MiB support + `PageTableManager16K::teardown`; `indbin.rs` `checked_add` + alignment + partial-load cleanup + SHA-256 integrity digest.
- **Verification:** `heap_alignment_and_growth_test` (`16..16384 B`, `> 1.5 MiB`), `tlbi_va_mask_test`, `address_space_switch_away_before_destroy` assert, `indbin_overflow_fuzz`, `0` frame leak on error, QEMU Stage 155 100-cycle soak.

### Phase M3 — Bootstrap Allocator, 6 GiB DRAM, Refcounts, CoW & ASID Coordination (`P1`)
- **Scope (`DEF-P0-07`, `DEF-P0-09`, `DEF-P0-11`):** Implement 6-way DTB memory classification + bootstrap bump allocator + dynamic multi-zone `MemZone` bitmaps (`hanoip` >`256 MiB`..`6 GiB`); separated 4 KiB subframe pool + `u16` per-4K refcounts + `REAP_QUEUE`; real `ASID_ALLOCATOR` with lock-free remote-CPU snapshot & rollover ack; `EC=0x24` `CoW` BBM fault handling; wire `PRESSURE_MANAGER` + `OOM_KILLER`.
- **Verification:** SM7150 DTB hole exclusion test (`HW-G1`), `>350` process 8-bit ASID rollover soak, CoW isolation test, deterministic OOM test.

### Phase M4 — Minimum Safe EL0 (`M4-A`) & Complete Microkernel ABI (`M4-B`)

| Milestone | Capabilities Included | Strictly Required Before **`M5`**? | Required Before **`M8-B` Production Apps**? |
| :--- | :--- | :---: | :---: |
| **`M4-A` (Minimum Safe EL0 Foundation)** | `copy_from_user`/`copy_to_user` replacing all raw user casts (`DEF-P0-05`), `CapTable` rejecting `gen == 0` (`DEF-P0-04`), safe `AddressSpace` ownership/retirement (`M2`/`M3`), ASID safety, `SYS_IPC_SEND`/`RECV`/`CAP_MINT`/`REVOKE`/`CAP_DROP`/`FB_INFO`/`TOUCH_POLL`/`SHM_MAP` (bounds+quota+unmap), per-CPU **`Idle` `wfi` task** (no `-11` suicide), `initd`/`devmgr`/`logd`/`uxd` least-privilege bootstrap caps, child EL0 fault containment. | **YES (Mandatory)** | YES |
| **`M4-B` (Complete Microkernel ABI)** | `SYS_IPC_CALL` / `SYS_IPC_REPLY` one-shot `ReplyCap`, FIFO multi-waiter endpoints (removing 1-waiter `EBUSY`), `SYS_NOTIFY_CREATE`/`SIGNAL`/`WAIT` bitmask coalescing, CDT cross-process cascading revocation + `CapFastCache` epoch invalidation, `PolicyEngine` + `ConsentBroker` syscall gates + rotating `AuditLog` checkpoints, `SYS_MMAP`/`MUNMAP`/`SHM_UNMAP`, blocking `SYS_WAITPID` & manifest-gated `SYS_SPAWN`. | **NO** (Decoupled so `M5` lands fast cleanly) | **YES (Mandatory)** |

### Phase M5 — `hanoip` Core-0 EL0 Runtime Parity (`P1`)
- **Scope (`DEF-P0-13`):** Retire [`kernel/src/main.rs:215`](file:///Users/dhan/IndOS/kernel/src/main.rs#L215) EL1 loop cleanly via Core-0 `enter_runtime()` launching built-in `initd` -> `devmgr`/`logd`/minimal EL0 `uxd` (`4 KiB` `TTBR0`, `M4-A` hardened syscalls). Build `el0-userspace` for both QEMU and `hanoip`.
- **Verification (`HW-G2`):** EL0 `uxd` renders interactive test surface & handles physical touch on `ZD2225QGHM` Core 0; child EL0 fault kills only child (`-11`), leaving `uxd`/`initd` alive.

### Phase M6 — Staged SMP (`Core 0 -> 2 -> 4 -> 8`) & DTB PSCI (`P1`/`P2`)
- **Scope (`DEF-P0-14`):** `TPIDR_EL1` `[PerCpu; 8]`; parse `/psci` `method` (`smc`/`hvc`) dynamically from DTB (`dtb.rs`); per-CPU `IrqSpinlock`-protected runqueues (optional lockless upgrade ONLY if `PERF-04`/`PERF-14` proves contention); secondary assembly `secondary_entry` + `GICR` redistributor init; hardware `ICC_SGI1R_EL1` SGIs (Reschedule, TLB sync, Panic Halt).
- **Mandatory Core-Count Gates (`HW-G3` + QEMU `-M virt,gic-version=3`):**
  1. `Stage 1 (Core 0)` baseline (`M5`).
  2. `Stage 2 (2 Cores: 0+1 Silver)` -> Timer + GICv3/SGI + Scheduler + Remote TLB/ASID isolation pass.
  3. `Stage 3 (4 Cores: 0..3 Silver)` -> QEMU `-smp 4 -machine virt,gic-version=3` + `hanoip` 4-core stress pass.
  4. `Stage 4 (8 Cores: 0..5 Silver + 6..7 Gold)` -> Heterogeneous cluster soak + `PERF-04/05/06/14` validation.

### Phase M7 — Decoupled Hardware Completion (`M7-A` Core-0 vs `M7-B` SMP)
- **`M7-A` (Single-Core Interrupt-Driven Hardware & Power — Runs on Core 0 right after `M4-A`/`M5`, NO `M6` wait):** Wire GICv3 SPIs (`UFS 265`, `DWC3 133`, `GENI`, `Touch GPIO 9 EXTI`) -> `WFI` idle (`PERF-12` `>90%` static idle residency); verify `PM6150` `QG`/`ADC5`/`SMB5`/`RTC`/`TSENS` against live hardware (`HW-G4`); complete `sdhci_hanoip.rs` block R/W + UFS `IndFs` 100-reboot endurance soak; preserve DMA descriptor programming in trusted EL1/bounded pools (`ADR-R03`); export multi-touch slots (`MAX_TOUCH_FINGERS=10`).
- **`M7-B` (SMP-Aware Driver Framework & Coordinator — Follows `M6` + `M7-A`):** Multi-core SPI affinity routing (`GICD_IROUTER`), cross-core DMA cache/IPI completion hooks, full `DEVICE_MANAGER`/`IRQ_BROKER`/`DMA_BROKER` binding for non-DMA or bounded-pool EL0 drivers.

### Phase M8 — Independent UI Consolidation (`M8-A`) & Package Auth + Connectivity (`M8-B`)
- **`M8-A` (UI Stack Consolidation — Requires `M5` + `M4-B`, NO Wi-Fi/SMP block):** Retire `kernel/src/ui/` (`59` files) from EL1 cleanly; promote [userspace/ux](file:///Users/dhan/IndOS/userspace/ux/src/main.rs) (`uxd.indbin`) over double-buffered `SYS_SHM_MAP` + `Notification` VSync/touch; integrate `Settings`, `Display Lab`, `TouchTest`.
- **`M8-B` (App Authenticity & Wireless/Modem Bring-Up — Requires `M4-B` + `M7-A`):** Implement `ADR-R08` Ed25519 manifest signing + Root CA + CRL + `indos_persist` anti-rollback cleanly inside `SYS_SPAWN` + `StoreApp`; bring up SM7150 TZ PAS PIL & GLINK/QRTR -> `WCN3990` Wi-Fi (`userspace/net`) / BT + MPSS telephony telemetry on silicon (`HW-G5`).

### Phase M9 — Independent Multimedia, SMMU & AIS Programmes
- **`M9-A` (Graphics & DMA Isolation):** Enable ARM **SMMU-500** context banks (unlocking full untrusted/EL0 DMA `DmaWindow` isolation), bring up `Adreno 618` KGSL + `120 Hz` MDSS ping-pong page flip (measuring vs confirmed active DFPS mode).
- **`M9-B` (Audio Pipeline):** ADSP GLINK audio RPC + `WCD937x` / `AW882xx` / `FSA4480` PCM routing (`audiod` at EL0).
- **`M9-C` (Sensors & Camera):** SSC sensor hub (accelerometer/gyro/prox/ALS auto-rotate & adaptive brightness) + Camera CSI/ISP (`camerad`).
- **`M9-D` (Production AIS & Inference):** Connect real capability-gated EL0 `aisd` (`userspace/ais`) using `ConsentBroker` + `AuditLog` + NPU/NEON runtime.

---

## 3. QEMU vs. `hanoip` Parity Matrix (Updated)

| Verification Area | QEMU (`virt`) Target | Moto G60 (`hanoip`) Parity Gate |
| :--- | :--- | :--- |
| **GIC Verification** | **Both `gic-version=2` (existing regression) AND `-machine virt,gic-version=3` (SGI/GICR/SRE parity)** | Native SM7150 GICv3 (`GICD`/`GICR`) with `ICC_SRE_EL2/EL1` hardware readback (`M1-D`) |
| **PSCI Conduit** | DTB `/psci` `method = "hvc"` parsed dynamically (`M6`) | DTB `/psci` `method = "smc"` parsed dynamically (`M6`) |
| **Kernel -> EL0 Boot** | Shared `enter_runtime()` (`Stage 155`) | Shared `enter_runtime()` on Core 0 (`M5`, retiring `main.rs:215`), then Cores `0..7` (`M6`) |
| **Diagnostics** | UART + `ramoops` in-RAM mirror | Fallback chain: `ramoops` -> UFS `indos_persist`/`kpan` -> Emergency FB -> USB `dwc3` CDC-ACM (`M0-D`) |
| **Untrusted Apps** | Sandbox security & signature negative tests | Signature + Manifest + CRL + Anti-Rollback `SYS_SPAWN` (`M8-B`) |

---

## 4. Six-Stage Hardware Completion Ladder *(Preserved & Grounded in `HW-G0..G6`)*
`1. Source Exists -> 2. Compiles -> 3. Initializes (clocks/resets) -> 4. Hardware Responds (chip ID/IRQ readout) -> 5. Hardware Operates Correctly (real sector/pixel/packet payload) -> 6. Sustained-Load & Regression Verified (multi-minute soak + error recovery + power/thermal)`.

---

## 5. Final Review Summary

1. **Architecture Decisions Retained:** `ADR-R01` (true EL0 microkernel on both platforms), `ADR-R02` (`kernel/src/ui` frozen & moved to EL0 `uxd`), `ADR-R05` (`IND_OS_IPC_ABI_SPECIFICATION.md` register IPC + SHM), 6-stage hardware validation ladder, Core-0 EL0 before SMP.
2. **Decisions Modified / Added:**
   - `M0` split (`M0-A..D`) making USB CDC-ACM non-blocking via `ramoops`/UFS/FB diagnostic fallback; `M1` split (`M1-A..E`) with formal lock hierarchy + GIC EL2/EL3 readback + MIDR errata proof.
   - `M4` split (`M4-A` minimum safe EL0 for `M5` vs `M4-B` full ABI/CDT/Audit checkpoints); `M7`, `M8`, `M9` split to drop artificial SMP blocks on Core-0 drivers (`M7-A`) and UI consolidation (`M8-A`).
   - `ADR-R03`/`ADR-R04`: Explicit DMA retention in EL1/bounded pools until SMMU-500 (`M9-A`), epoch-synced `CapFastCache`, persistent `AuditLog` checkpoints.
   - `ADR-R06`: DTB `/psci` parsing, spinlock-protected per-CPU runqueues before lockless, staged `1->2->4->8` core gates.
   - `ADR-R08` & `ADR-R09`: Cryptographic `.indbin` signing/manifest/CRL/anti-rollback separated from checksums; central 44-bit VA `tlbi` encoding + active-CPU `AddressSpace` retirement/`REAP_QUEUE` without global spinlocks held across remote acks.
3. **Technical Assumptions Requiring Hardware Verification on `ZD2225QGHM`:**
   - Actual active panel refresh mode (`detected_hw_hz`: `60`, `90`, or `120 Hz` in `display_panel.rs:576`) & post-tap brightness stability (`M0-C`).
   - Whether DWC3 QUSB2 enumerates macOS CDC-ACM reliably cleanly across boots (`M0-D`).
   - Actual EL2 vs EL1 entry state, `ICC_SRE_EL2` / `ICC_SRE_EL1` mutability/values under ABL (`M1-D`).
   - Exact `MIDR_EL1` / `REVIDR_EL1` silicon steppings of `6x Kryo 470 Silver + 2x Gold` (`M1-E`, determining `2441007` policy).
   - Exact SM7150 DTB `/memory`, `/reserved-memory` `no-map` holes above `256 MiB`, and `/psci` node (`M3`, `M6`).
   - ABL TZ/PSCI `CPU_ON` behavior across Silver (`0..5`) and Gold (`6..7`) clusters (`M6`).
4. **Revised Milestone Dependency Graph:** Documented in full in [IND_OS_DEPENDENCY_GRAPH.md](file:///Users/dhan/IndOS/IND_OS_DEPENDENCY_GRAPH.md) (`M0-A..D -> M1-A..E -> M2 -> M3 -> M4-A -> M5`, with `M7-A` & `M4-B` branching cleanly without SMP waits).
5. **First Independently Testable Implementation Tasks:**
   - **`M0-A` + `M0-B`:** Verify baseline & fix `services/telephony.rs` (`87/87` green host suite).
   - **`M0-C` + `M0-D`:** Physical G60 verify of existing image + `ramoops`/UFS/FB fallback + CDC-ACM test.
   - **`M1-A` & `M1-B`:** Fix `exceptions.s` `x0`/`x1` clobber + `panic_exception` → `ramoops` persistence.
   - **`M1-C`, `M1-D`, `M1-E`:** Lock-ordering spec + `IrqSpinlock`, GIC SRE hardware probe, `MIDR`/`REVIDR` errata verification.
6. **Remaining Risks Before `M5` Physical EL0 Parity:** `usb_dwc3` silence leaving early `hanoip` debugging reliant on `ramoops`/UFS/FB; undocumented ABL/TZ `no-map` holes inside >`256 MiB` RAM banks (`M3`); single-core `AddressSpace` switch-away vs `REAP_QUEUE` edge cases; missing `qemu-system-aarch64` locally delaying pre-hardware EL0 integration validation unless QEMU/Docker is restored.
7. **Remaining Risks Before `M6` Real SMP:** `spinlock`-to-`IrqSpinlock` lock-rank inversions under real GICv3 IRQs (`M1-C`); Kryo 470 Silver `2441007` silicon errata ambiguity (`M1-E`); SM7150 cluster power-collapse / PSCI `CPU_ON` firmware quirks on Gold cores (`6..7`); deadlocks if ASID rollover or `AddressSpace` teardown holds scheduler/allocator spinlocks across remote IPI acks (`ADR-R09`); local QEMU running `-machine virt,gic-version=2` by default instead of explicit `gic-version=3` until acceptance harness updates (`M6`).

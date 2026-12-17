# IND OS — Architecture Decisions & Target Consolidation Plan (Review 2 Refined)

- **Baseline Date:** `2026-12-12`
- **Git Commit:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`81d3e05`) + preserved working tree (`kernel/` & `userspace/` unmodified during planning)
- **Purpose:** Authoritative architectural decisions refined after independent technical review so implementation proceeds without ambiguity or mid-implementation redesigns.

---

## Decision Record Index

| ADR ID | Decision Topic | Chosen Direction | Status |
| :--- | :--- | :--- | :--- |
| **ADR-R01** | Execution Model (`EL0` Microkernel vs `EL1` Monolith) | Strict **Capability Microkernel with EL0 Services & UI** on **both** QEMU and `hanoip` | **Retained** |
| **ADR-R02** | Kernel vs Userspace UI Duplication (`kernel/src/ui` vs `userspace/ux`) | **Single UI codebase in EL0 (`uxd`)**; freeze and incrementally migrate `kernel/src/ui` out of EL1 (`M8-A`) | **Retained / Split** |
| **ADR-R03** | Driver Privilege Boundary & DMA Isolation | **Hybrid EL1 Bus-Bottom + EL0 Driver-Top** with strict MMIO/IRQ/DMA/SMMU boundary rules; DMA stays in trusted EL1 or bounded pools until SMMU isolation verified | **Modified (Hardened)** |
| **ADR-R04** | Capability, CDT Revocation & Audit Persistence Spine | Per-process `CapTable` + lock-ordered CDT + `CapFastCache` epoch invalidation + rotating `AuditLog` with persistent UFS/ramoops checkpoints | **Modified (Hardened)** |
| **ADR-R05** | Syscall & IPC Fastpath ABI | Register-payload `SEND`/`RECV`/`CALL`/`REPLY`/`NOTIFY` + zero-copy `SHM` + `copy_*_user` ([IND_OS_IPC_ABI_SPECIFICATION.md](file:///Users/dhan/IndOS/IND_OS_IPC_ABI_SPECIFICATION.md)) | **Retained / Specified** |
| **ADR-R06** | SMP, PSCI & Locking Architecture | `TPIDR_EL1` per-CPU state + DTB `/psci` `method` discovery + **spinlock-protected per-CPU runqueues** (lockless deferred until `PERF-04`/`14` proof) + `1 -> 2 -> 4 -> 8` staged bring-up | **Modified (De-risked)** |
| **ADR-R07** | Physical vs QEMU Runtime Parity | Single unified boot path (`main.rs:215` retired at `M5`); Core-0 drivers decoupled from SMP (`M7-A` before SMP `M7-B`) | **Modified (Decoupled)** |
| **ADR-R08** | Application Authenticity vs Payload Checksum | Separate CRC/digest integrity (`M2`) from **Ed25519 manifest + key trust + revocation + rollback protection (`M8-B`)**; never authorize untrusted code on checksum alone | **New (Review 2)** |
| **ADR-R09** | Central TLB Encoding & Address-Space Retirement | Exact `[43:0]` VA masking for `TLBI VAAE1IS`/`VAE1IS`, active-CPU tracking, switch-away + remote ack (no global locks held while waiting), deferred reaping | **New (Review 2)** |

---

## Detailed Architectural Decisions

### ADR-R01 — Target Execution Model: True EL0 Microkernel on Both Platforms *(Retained)*
- Retire the `hanoip` bypass in [`kernel/src/main.rs:215`](file:///Users/dhan/IndOS/kernel/src/main.rs#L215) (`run_interactive_display_loop() -> !`) in favor of a unified dual-granule (`16K` EL1 / `4K` EL0) capability microkernel running Core-0 EL0 daemons first (`M5`), then staged SMP (`M6`).

### ADR-R02 — Consolidate UI Stack (`kernel/src/ui/` vs `userspace/ux/`) *(Retained, Scheduled at `M8-A`)*
- Freeze `kernel/src/ui/` (`~59` files) against new application features. Keep only minimal early boot-splash & `panic.rs` emergency text inside EL1. Move the shell and compositor cleanly into EL0 `uxd.indbin` (`userspace/ux`) during **`M8-A`** (independent of `M8-B` connectivity/Store).

### ADR-R03 — Driver Privilege Boundary & DMA Isolation Contract *(Modified)*
Every EL0 driver or device-accessing service MUST obey this explicit hardware isolation contract:

| Resource / Lifecycle Concern | Required Kernel Enforcement | Interim Safety Constraint (Before Full SMMU) |
| :--- | :--- | :--- |
| **MMIO Access** | `CapType::Device(id)` + `MemoryRegion` restricted strictly to page-aligned (`>= 4 KiB` or guarded sub-page) peripheral base/size from validated DTB; mapped `Device-nGnRE` (`UXN=1`, `PXN=1`) ONLY into authorized driver `TTBR0`. | Cross-driver MMIO isolation only when peripheral registers sit on separate 4 KiB pages; shared clock/reset blocks (`GCC`, `TLMM`, `SPMI`) stay behind trusted EL1 resource multiplexers (`hanoip_resources.rs`). |
| **IRQ Delivery & Ack** | `IRQ_BROKER` binds `CapType::Interrupt(intid)` to one `NotificationObject` + bit. Kernel ISR masks line/level SPI at GIC (`GICD_ICENABLER`/priority), EOIs (`ICC_EOIR1_EL1`), and signals bit; EL0 driver re-arms via explicit `SYS_IRQ_ACK` syscall after clearing device status. | Never expose raw `GICD`/`GICR` MMIO pages to EL0. |
| **DMA Ownership & Pinning** | `DMA_BROKER` issues `CapType::DmaWindow(id)` tied to explicitly **pinned** physical RAM frames (`pin_count > 0`, exempt from OOM reclaim/page-out/CoW sharing while armed). | **Mandatory Rule:** Until SM7150 **ARM SMMU-500** stage-1/stage-2 isolation (`M9-A`) is verified on silicon, **all DMA-mastering hardware (`UFS`, `DWC3`, `SDHCI`, `WCN3990`, `MDSS`, `Adreno`, `Camera`) MUST keep descriptor programming in trusted EL1** or strictly restrict DMA targets to pre-carved, kernel-pinned, bounded contiguous pools! |
| **IOMMU / SMMU Restriction** | `M9-A` configures per-stream `SMMU` context banks mapping ONLY the active `DmaWindow` IOVA range for untrusted/EL0 device DMA (`no access` elsewhere in DRAM). | No untrusted EL0 binary may ever program physical DMA addresses directly. |
| **Cache Coherency** | Explicit DMA direction lifecycle: `ToDevice` -> `dc cvac` clean before doorbells; `FromDevice` -> `dc civac` clean+invalidate **after** DMA completion before EL0 read; `Normal-NC` coherent rings marked non-cacheable consistently (zero WB/NC alias across `PHYS_DIRECT_MAP` vs user PTEs!). | Kernel validates coherency attributes before granting `DmaWindow`. |
| **Revocation & Process Death** | On `SYS_CAP_REVOKE` or driver exit/crash: (1) mask device IRQ line; (2) quiesce/reset DMA engine or halt IOMMU stream before unpinning DMA frames; (3) unmap MMIO/`DmaWindow` PTEs + TLB shootdown (`ADR-R09`); (4) notify supervisor (`devmgr`/`initd`). | Unpinning pinned DMA pages before hardware quiesce is forbidden (prevents physical DMA UAF). |

### ADR-R04 — Capability CDT Synchronization, `CapFastCache` & Persistent Audit *(Modified)*
1. **Strict Generation Enforcement (`M4-A`):** `CapTable::get`/`get_mut`/`revoke` reject `gen == 0` unconditionally (`if gen == 0 || self.generations[idx] != gen { return Err(EBADF); }`).
2. **CDT Revocation Synchronization & `CapFastCache` (`M4-B`):**
   - Maintain kernel **CDT nodes** indexing `(owner_pid, slot) -> first_child / next_sibling` within bounded kernel pool.
   - `SYS_CAP_REVOKE` follows global Lock-Order `PROCESS_MANAGER -> CDT_LOCK -> CapTable/SHM -> Scheduler/TLB_IPI` (`M1-C` order; never reverses into allocator locks).
   - Every `CapTable` maintains a monotonic `revocation_epoch: u64` (`AtomicU64`). `CapFastCache` (`ipc/endpoint.rs:16`) stores `(cached_handle, cached_epoch, cached_rights, cached_badge)` and **misses cleanly** whenever `cap_table.revocation_epoch != cached_epoch` (O(1) coherence across threads/revocations).
3. **`AuditLog` Persistence, Rotation & Recovery (`M4-B` + `M7-A`):**
   - Replace the 128-entry hard-stop (`audit/log.rs:62`) with a dual-tier **in-memory ring (`MAX_AUDIT_ENTRIES = 128`) + checkpoint anchor**:
     - Reserve slots `124..127` strictly for emergency kill-switch/revocation records.
     - Each full ring batch (`0..119`) computes a signed/hashed **Epoch Checkpoint Anchor** (`chain_root_hash`, `last_seq`) persisted asynchronously via `auditd` to `indos_persist` (`IndFs` WAL journal) and mirrored minimally in `ramoops` (`last_kmsg`) across resets.
     - On incomplete power-cut write during checkpoint flush: WAL CRC32C replays last committed anchor cleanly, preserving cryptographic chain verifiability (`INV-AUD-001`) without halting security enforcement.

### ADR-R05 — Complete Syscall & IPC ABI *(Retained / Detailed Separately)*
Fully specified in [`IND_OS_IPC_ABI_SPECIFICATION.md`](file:///Users/dhan/IndOS/IND_OS_IPC_ABI_SPECIFICATION.md).

### ADR-R06 — SMP, DTB PSCI Discovery & Runqueue Synchronization *(Modified)*
1. **Per-CPU Anchor (`TPIDR_EL1`):** Allocate a static `[PerCpu; MAX_CPUS]` array (`MAX_CPUS = 8` matching SM7150 `6x A55 + 2x A76`) aligned to cache-line (`64 B`). Each core writes `&PER_CPU[cpu_id]` into `TPIDR_EL1` during primary/secondary assembly entry, holding: `cpu_id`, `mpidr`, `kernel_stack_top`, `saved_kernel_ctx` (replacing `static mut KERNEL_SAVED_CONTEXT` at `task/mod.rs:23`), `current_pid`, `active_aspace_id`, `idle_task`, `local_runqueue` (IRQ-safe spinlock protected), and IPI pending bitmask.
2. **DTB PSCI Conduit Discovery (No Platform Hardcoding):** Extend `mm/dtb.rs` to parse `/psci` (`compatible = "arm,psci-1.0"` / `"arm,psci-0.2"`, `method = "smc"` vs `"hvc"`). Secondary bring-up and `SYSTEM_RESET`/`SYSTEM_OFF` dispatch via the discovered conduit (falling back safely with explicit error log if `/psci` node absent).
3. **Runqueue Locking Strategy:** Start with **per-CPU runqueues protected by `IrqSpinlock`** (respecting global lock hierarchy `SCHED_GLOBAL < RUNQUEUE[low_cpu] < RUNQUEUE[high_cpu]`) plus work-stealing `try_lock()` during idle. **Lockless Chase-Lev / MPSC runqueues are NOT mandatory** unless `PERF-04` / `PERF-14` (`M6`) demonstrates lock contention exceeding target scheduling latency.
4. **Secondary-Core Startup Contract & Staged Enablement:**
   - Secondary entry (`secondary_entry` in `boot.s`): entered at EL2 or EL1 with MMU off -> drop EL2->EL1 preserving `ICC_SRE_EL2` (`M1-D`) -> load shared `TTBR1_EL1`, `MAIR_EL1`, `TCR_EL1`, `VBAR_EL1` -> set `TPIDR_EL1` -> init private `GICR` redistributor (`GICR_WAKER`, `PPI 18` virtual timer IRQ) + `ICC_*_EL1` -> mark `CpuState::Online` with Release barrier -> `isb` -> enter scheduler loop / idle `wfi`.
   - **Mandatory Staged Gates:** `Stage 1: Core 0` (`M5`) -> `Stage 2: 2 Cores` (`0+1` Silver) -> `Stage 3: 4 Cores` (`0..3` Silver) -> `Stage 4: 8 Cores` (`0..5 Silver + 6..7 Gold`), passing timer, GICv3/SGI IPI, scheduler, and cross-core TLB isolation at every stage.

### ADR-R07 — QEMU / `hanoip` Parity & Driver SMP Decoupling *(Modified)*
- Single-core hardware drivers that are safe via `IrqSpinlock` (`UFS SPI 265`, `Touch GPIO 9`, `DWC3 SPI 133`, `PM6150`, `SDHCI2`, `WFI` idle) land in **`M7-A` cleanly on Core 0 without waiting for SMP (`M6`)**, accelerating physical validation. SMP-aware multi-queue bindings and secondary-core IRQ routing follow in **`M7-B`** after `M6` clears.

### ADR-R08 — Application Authenticity vs. Payload Checksum *(New — Review 2)*
[`loader/indbin.rs:34`](file:///Users/dhan/IndOS/kernel/src/loader/indbin.rs#L34) defines only a 32-bit `checksum` field. CRC32/SHA-256 validates **storage/wire integrity ONLY**, never **origin authenticity or authorization**:
1. **Phase `M2` (`INDBIN` Integrity):** Compute SHA-256/CRC32C over header + `.text` + `.data` before loading built-in kernel-embedded images (`initd`, `devmgr`, `logd`, `uxd` embedded in signed kernel `.img` verified by hardware AVB 2.0).
2. **Phase `M8-B` (External / Third-Party Application Authenticity Before `SYS_SPAWN` of Store Apps):** Extend `.indbin` v2 envelope cleanly with a trailing/detached **Signed Application Bundle (`INDBIN + Manifest + Signature`)**:
   - **Manifest:** `app_id`, `version_code: u64` (monotonic anti-rollback), `signer_key_id`, `requested_caps` (`CapRights` / `Device` / `Net` whitelist), `sha256_payload: [u8; 32]`.
   - **Cryptographic Signature:** **Ed25519** signature over canonical `(INDBIN_header + payload_hash + manifest)` (`no_std` pure Rust verifier inside security/store gate).
   - **Trusted Keystore:** Immutable compiled-in IND OS Root CA public key + signed intermediate Store keys stored read-only/integrity-verified.
   - **Revocation & Anti-Rollback:** Kernel/security daemon maintains signed key/app **CRL (Revocation List)** and persists per-app/security-epoch **`min_version` counter in `indos_persist` / RPMB-backed store**, rejecting downgrades cleanly. Untrusted external `.indbin` binaries MUST fail `SYS_SPAWN` with `EPERM` unless valid signature + manifest + non-revoked key + version `>= min_version` all pass.

### ADR-R09 — Centralized TLB Encoding & Address-Space Lifecycle *(New — Review 2)*
1. **Central Architectural TLBI Module (`mm/tlb.rs`):** All kernel & user invalidations route through typed helpers verifying ARMv8-A `TCR_EL1.T0SZ=16 / T1SZ=16` (`48-bit` active VA regime):
   - **`TLBI VAAE1IS, Xt` (Kernel `TTBR1` / global all-ASID page):** Operand `Xt = ((va as u64) >> 12) & 0x0000_0FFF_FFFF_FFFF` (`VA[55:12]`, strict **44-bit mask** zeroing bits `[63:44]` so `0xFFFF_...` kernel VAs never corrupt `TTL[47:44]`/`RES0[51:48]`).
   - **`TLBI VAE1IS, Xt` (Scoped User `TTBR0` `(ASID, VA)` page):** Operand `Xt = ((asid as u64) << 48) | (((va as u64) >> 12) & 0x0000_0FFF_FFFF_FFFF)`.
   - **`TLBI ASIDE1IS, Xt` (`ASID` flush):** Operand `Xt = (asid as u64) << 48`.
   - **`TLBI VMALLE1IS`:** Full EL1/EL0 broadcast flush used strictly on bounded ASID generation rollover.
   - **Break-Before-Make (BBM) & Errata Sequence:** `Write PTE = 0` -> `dsb ishst` -> `tlbi ...` (+ `errata.rs` repeat when active CPU erratum flag set) -> `dsb ish` -> `isb` -> update PTE or release physical frame.
2. **Safe Address-Space Retirement (No Unsafe Unconditional `Drop` on Live Spaces):**
   - `AddressSpace` tracks `active_cpu_mask: AtomicU8` (bitmap over `0..MAX_CPUS`) updated atomically when `activate()`/`switch_to()` changes `TTBR0_EL1`.
   - Destruction / `Drop` enforces **precondition**: caller MUST have transitioned state to `Retiring`, removed process from all runqueues, and observed `active_cpu_mask == 0` (either locally switching away to kernel/idle `TTBR0` first, or sending a reschedule SGI & waiting **outside** any global scheduler/allocator spinlock).
   - **Deferred Reaping Queue:** If an owning CPU tries to drop an `AddressSpace` while `active_cpu_mask != 0`, enqueue `(AddressSpace, retired_frames)` onto a lock-guarded `REAP_QUEUE`, trigger switch-away / reschedule IPI, and complete page-table teardown + `SLAB`/`FRAME` free + `ASID` bitmap release ONLY once `active_cpu_mask == 0` AND all remote TLB shootdown acks complete.
3. **ASID Rollover Coordination:** Collect active `(cpu_id, active_asid)` snapshots -> release global allocator lock or use brief atomic snapshot/generation protocol -> broadcast `TLBI VMALLE1IS` / remote CPU `TlbSync` SGI ack -> bump `asid_generation` -> clear retired bits cleanly without ever holding `FRAME_ALLOCATOR`/`SCHEDULER` spinlocks across inter-core IPI waits.

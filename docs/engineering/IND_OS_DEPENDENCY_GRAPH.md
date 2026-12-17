# IND OS — Foundation Recovery Dependency Graph (Review 2 Refined)

- **Baseline Date:** `2026-12-12`
- **Git Commit:** `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (`81d3e05`)
- **Rule:** Dependencies follow true technical causality. Single-core drivers and UI work are NOT artificially blocked on SMP (`M6`), and early kernel hardening (`M1`–`M3`) does NOT block if USB CDC-ACM hardware bring-up takes longer (`M0-D` fallback hierarchy covers diagnostics).

---

## 1. Revised Milestone Dependency DAG

```
  ┌─────────────┐   ┌──────────────────┐   ┌───────────────────────┐   ┌────────────────────────────────┐
  │ M0-A        │   │ M0-B             │   │ M0-C                  │   │ M0-D                           │
  │ Git/Build/  │   │ Telephony Dial/  │   │ Existing G60 Image &  │   │ Diagnostic Fallback Hierarchy  │
  │ Baseline    │   │ Mute/Hangup Fix  │   │ Display/Touch/DFPS Hz │   │ (ramoops > UFS > FB > DWC3 CDC)│
  └──────┬──────┘   └────────┬─────────┘   └───────────┬───────────┘   └───────────────┬────────────────┘
         └───────────────────┴─────────────────────────┴───────────────────────────────┘
                                                       │ (Minimum: M0-A green + M0-D fallback ready; M0-D USB optional)
                                                       ▼
  ┌─────────────────────────────────────────────────────────────────────────────────────────────────────┐
  │ M1: Hardware-Safe Core Hardening (5 Independently Reviewable Tasks)                                │
  │  [M1-A Exception x0/x1]  [M1-B Panic+ramoops]  [M1-C Lock Order + IrqSpinlock]                     │
  │  [M1-D GIC EL2/EL3 SRE Readback]               [M1-E CPU Errata MIDR/REVIDR Proof]                 │
  └──────────────────────────┬───────────────────────────────────────────┬──────────────────────────────┘
                             │                                           │
                             ▼ (Core-0 sound traps + locks)              ▼ (Core-0 diagnostics + MMU base)
  ┌───────────────────────────────────────────────┐                      │
  │ M2: Heap Align, Safe Lifecycle & Central TLBI │                      │
  │ - heap.rs align > 16 + discontiguous growth   │                      │
  │ - Central 44-bit VA tlbi + BBM/unmap order    │                      │
  │ - Single-core switch-away/reap + INDBIN check │                      │
  └──────────────────────────┬────────────────────┘                      │
                             │                                           │
                             ▼                                           │
  ┌───────────────────────────────────────────────┐                      │
  │ M3: Bootstrap Allocator, 6 GiB DRAM & ASIDs   │                      │
  │ - 6-way memory taxonomy + bootstrap bump pool │                      │
  │ - Dynamic zone bitmaps + 4K refcounts + CoW   │                      │
  │ - ASID allocator + lock-free remote ack roll  │                      │
  └──────────────────────────┬────────────────────┘                      │
                             │                                           │
                             ▼                                           │
  ┌───────────────────────────────────────────────┐                      │
  │ M4-A: Minimum Safe EL0 Foundation             │                      │
  │ - copy_from/to_user, gen!=0, SHM bounds/unmap │                      │
  │ - Idle wfi task (no -11), child containment   │                      │
  │ - Basic SEND/RECV/MINT/FB_INFO/TOUCH_POLL     │                      │
  └──────────────────────────┬────────────────────┘                      │
                             │                                           │
             ┌───────────────┴────────────────────┐                      │
             ▼ (Minimum Safe EL0 proven)          ▼ (Full ABI track)     │
  ┌──────────────────────────┐         ┌──────────────────────────────┐  │
  │ M5: hanoip Core-0 EL0    │         │ M4-B: Complete Microkernel ABI │  │
  │     Runtime Parity       │         │ - CALL/REPLY, NOTIFY, queues │  │
  │ - Retire main.rs:215     │         │ - CDT revoke + CapFastCache  │  │
  │ - initd/devmgr/logd/uxd  │         │ - Policy + Audit checkpoints │  │
  └──────────┬───────────────┘         └──────────────┬───────────────┘  │
             │                                        │                  │
             ├──────────────────────────┐             │                  │
             │                          ▼             ▼                  │
             │             ┌──────────────────────────────────────────┐  │
             │             │ M7-A: Single-Core Interrupt-Driven HW    │◄─┘ (Core-0 only; NO SMP needed!)
             │             │ - GIC SPI ISRs (UFS 265, DWC3 133, GPIO9)│
             │             │ - Real WFI idle residency + PM6150 verify│
             │             │ - SDHCI2 block R/W + UFS soak            │
             │             └──────────────────┬───────────────────────┘
             │                                │
             ▼                                │
  ┌───────────────────────────────────┐       │
  │ M6: Staged SMP & DTB PSCI         │       │
  │ - TPIDR_EL1 PerCpu + DTB /psci    │       │
  │ - Spinlock per-CPU runqueues      │       │
  │ - Gate: 1 -> 2 -> 4 -> 8 cores    │       │
  └──────────┬────────────────────────┘       │
             │                                │
             ├───────────────┬────────────────┘
             ▼               ▼
  ┌───────────────────┐   ┌──────────────────────────────────────────┐
  │ M7-B: SMP-Aware   │   │ M8-A: UI Stack Consolidation (`uxd`)     │
  │  Driver Framework │   │ - Retire kernel/src/ui/ from EL1         │
  │ - Multi-core IRQs │   │ - Full shell/widgets on SHM swapchain    │
  │ - Full DMA/IRQ EL0│   └───────────────────┬──────────────────────┘
  └─────────┬─────────┘                       │
            └────────────────┬────────────────┘
                             ▼
            ┌──────────────────────────────────────────────────────┐
            │ M8-B: Signed App Packages & Wireless/Modem Bring-Up  │
            │ - Ed25519 manifest + CRL + rollback -> real SYS_SPAWN│
            │ - TZ PAS PIL + GLINK/QRTR -> WCN3990 Wi-Fi/BT + netd │
            └──────────┬──────────────┬───────────────┬────────────┘
                       │              │               │
                       ▼              ▼               ▼
            ┌──────────────┐ ┌──────────────┐ ┌──────────────┐ ┌──────────────┐
            │ M9-A         │ │ M9-B         │ │ M9-C         │ │ M9-D         │
            │ SMMU-500 +   │ │ ADSP/WCD937x │ │ SSC Sensors  │ │ Real EL0     │
            │ Adreno + MDSS│ │ /AW882xx PCM │ │ + Camera CSI │ │ aisd + NPU   │
            └──────────────┘ └──────────────┘ └──────────────┘ └──────────────┘
```

---

## 2. Verified Causal Ordering Rules (Updated)

| Dependency Rule | Exact Justification in Code & Hardware |
| :--- | :--- |
| **1. `M0-D` is non-blocking via Fallback Hierarchy** | `EarlyUart` is disabled on `hanoip` (`console::set_console_base(0)`), and `usb_dwc3.rs` has not been hardware-verified for host CDC-ACM enumeration. Therefore `M1`–`M3` MUST NOT stall if USB CDC-ACM fails: `ramoops` (`0x9c00_0000`+ tail), persistent UFS `indos_persist`/`kpan` crash records, emergency framebuffer banners, and bootloader logs form a verified fallback chain. |
| **2. `M1-A/B/C/D/E` precede `M2`/`M3`/`M5`/`M6`** | Fixing `exceptions.s` register saves (`M1-A`), `panic_exception -> ramoops` (`M1-B`), lock-rank verified `IrqSpinlock` (`M1-C`), EL2/EL3 `ICC_SRE_EL2` readback (`M1-D`), and MIDR/REVIDR errata proof (`M1-E`) prevents un-debuggable crashes and single-core interrupt deadlocks during MMU and EL0 testing. |
| **3. `M2` + `M3` precede `M4-A` (and Core-0 EL0 `M5`)** | Heap alignment (`heap.rs:80`), centralized masked `tlbi` (`ADR-R09`), active-CPU retirement + deferred reaping (`AddressSpace`), bootstrap + multi-bank DRAM discovery, 4K refcounts, and ASID allocation must work before multiple EL0 address spaces are spawned and destroyed. |
| **4. `M4-A` enables `M5` immediately (no wait on full `M4-B` / `M8-B` features)** | `M5` physical Core-0 EL0 parity requires only `M4-A` (safe `copy_*_user`, `gen != 0`, safe `SHM_MAP`/`UNMAP`, `Idle wfi` task, child fault isolation, static built-in `initd`/`devmgr`/`logd`/`uxd`). Full `CALL`/`REPLY`, CDT cross-process cascades, and `SYS_SPAWN` sit cleanly in `M4-B` and `M8-B`. |
| **5. `M7-A` is decoupled from `M6` SMP** | Single-core SPI interrupts (`UFS SPI 265`, `DWC3 SPI 133`, `Touch GPIO 9`), `WFI` idle power savings, `PM6150` verification, and `SDHCI2` R/W do NOT need 8-core SMP (`M6`); running them in `M7-A` on Core 0 speeds up power & peripheral validation. |
| **6. `M1-C/D/E` + `M5` + `TPIDR_EL1` + DTB `/psci` precede `M6` (`2->4->8`)** | `static mut KERNEL_SAVED_CONTEXT` (`task/mod.rs:23`), unverified `2441007` on Kryo Silver (`errata.rs:25`), and hardcoded PSCI conduits make enabling Cores `1..7` unsafe before `M5` + `M6` prerequisites pass. |
| **7. `M8-A` (UI Consolidation) is independent of `M8-B` (Store / Connectivity)** | Consolidating `kernel/src/ui` -> `userspace/ux` over `SHM` swapchain (`M8-A`) needs only `M5` + `M4-B`; it does NOT block on `WCN3990` Wi-Fi or cryptographic Store signing (`M8-B`). |
| **8. `M8-B` App Signing + `M9-A` SMMU-500 precede untrusted apps & untrusted DMA** | Untrusted `.indbin` binaries CANNOT run without Ed25519 manifest + key trust + CRL + anti-rollback (`M8-B`); untrusted/EL0 DMA drivers CANNOT program physical DMA without SMMU-500 (`M9-A`). |

---

## 3. Feature Freezes (Unchanged Core Discipline)

- **NO new UI apps, screens, animations, or themes** in `kernel/src/ui/` or `userspace/ux/` until `M5` and `M8-A`.
- **NO SMP (`PSCI CPU_ON`)** until `M1-C/D/E`, `M2`, `M3`, `M4-A`, `M5`, and `TPIDR_EL1` PerCpu pass their staged gates.
- **NO GPU (`M9-A`), Audio (`M9-B`), Camera/Sensors (`M9-C`), or AIS (`M9-D`)** coding until `M3`, `M5`, and `M7-A` clear.
- **NO executing untrusted third-party `.indbin` binaries** until `M4-B` + `M8-B` cryptographic authenticity & sandboxing pass.

# AIS Memory Policy Architecture: Predictive Allocation & Security Boundaries

**Document ID:** INDOS-ARCH-AIS-MEM  
**Version:** 1.0.0.0  
**Date:** 2026-11-01  
**Author:** Principal Operating System Engineer & AI Subsystem Architect  
**Standard:** Development Bible §8.12 (Phase 6), Rules N-01, N-02, N-03, N-04, N-10, N-13  
**Status:** Architecture Specification & Security Boundary Definition

---

## 1. Executive Summary

This document defines the architectural role, capabilities, and strict security boundaries of the **Artificial Intelligence Subsystem (AIS)** in managing memory on top of Ind OS's native 16 KB microkernel architecture.

A fundamental design tenet of Ind OS is that **the microkernel remains deterministic, capability-governed, and self-sufficient**. Memory safety and hardware translation must never depend on the correctness, availability, or latency of an AI model.

AIS operates strictly as an **asynchronous, advisory telemetry observer and predictive pre-warmer**. It observes macro-level memory usage trends and provides advisory hints (`mem_hint`) to user-space daemons and kernel allocators. It is strictly forbidden from executing on the critical allocation fast-path or modifying translation tables.

---

## 2. Constitutional Invariants & Negative Bounds

Under Rules N-04 (*Security enforcement*) and N-10 (*Requirement traceability*), the following negative invariants are binding across all phases:

| Invariant ID | Negative Requirement (What AIS MUST NOT Do) | Enforcement Mechanism |
|---|---|---|
| **INV-AIS-MEM-001** | **No Direct Hardware Mutation:** AIS shall never directly modify page tables, page descriptors, TTBR0/1, or TCR registers. | Hardware privilege isolation: AIS runs strictly in EL0; translation registers are privileged to EL1. |
| **INV-AIS-MEM-002** | **No Capability Bypass:** AIS shall never grant, expand, or bypass capability rights to any physical frame or virtual address space. | Capability spine: Allocations are mediated strictly via monotonic CSpace derivation in kernel space. |
| **INV-AIS-MEM-003** | **No Runtime Granule Switching:** AIS shall never attempt to reconfigure MMU translation granules (e.g., toggling between 4 KB and 16 KB). | `TCR_EL1` configuration is frozen at boot time; dynamic modification is prohibited. |
| **INV-AIS-MEM-004** | **No Hot-Path Latency:** AIS shall never sit synchronously in the fast path of `alloc()`, `free()`, or page-fault handling. | Kernel allocators are deterministic, $O(1)$ algorithms; AIS runs asynchronously via background telemetry. |
| **INV-AIS-MEM-005** | **No Ambient Memory Access:** AIS shall never inspect user process memory contents to derive memory policies. | AIS receives only macro-level metadata (frame counts, allocation rates, pressure tiers); raw memory is inaccessible. |
| **INV-AIS-MEM-006** | **Bounded Influence:** In-kernel allocators shall clamp all AIS advisory recommendations to hard deterministic budgets. | Kernel policy clamps: AIS recommendations cannot exceed pre-declared RAM thresholds or starve interactive tasks. |

---

## 3. Positive Capabilities & Permitted Functions

Operating within its strict sandbox, AIS delivers measurable efficiency improvements in four specific domains:

### 3.1 Predictive Pool Pre-Warming
* **The Problem:** Allocating and zeroing large contiguous 16 KB frames during sudden app launches (e.g., Camera capture pipeline requiring $64 \text{ MB}$ of DMA buffers) introduces frame drops and latency spikes.
* **AIS Action:** AIS observes user intent signals (e.g., user pulls down camera shortcut or unlocks phone during scheduled photo session) and emits a `mem_hint(PREWARM_POOL, class=16K, count=256)`.
* **Kernel Execution:** The background idle task zeros and reserves frames into an inactive ready pool before the application executes, reducing cold-start latency to zero.

### 3.2 Dynamic Slab Class Balancing
* **The Problem:** A 16 KB physical frame hosts sub-page slabs (e.g., 64 B, 256 B, 1 KB, 4 KB). Static pre-allocation of slabs causes internal fragmentation if the workload shifts from small IPC messages to large filesystem journal blocks.
* **AIS Action:** AIS analyzes 60-second moving averages of slab utilization from the `SP-30` telemetry ring buffer and recommends slab rebalancing:
  ```json
  {
    "telemetry_epoch": 10429,
    "advice": "ADJUST_SLAB_RATIO",
    "target_pool": "KERNEL_HEAP",
    "recommendation": {
      "shrink_class": "SLAB_256B",
      "expand_class": "SLAB_4KB",
      "frame_budget": 16
    }
  }
  ```

### 3.3 Proactive Cache Pacing & Eviction Forecasting
* **The Problem:** Standard LRU (Least Recently Used) cache eviction triggers reactively when memory pressure crosses 90%, causing sudden I/O thrashing during heavy memory pressure.
* **AIS Action:** AIS tracks multi-app lifecycle patterns and proactively advises user-space daemons (such as `devmgr` and `store`) to flush clean file caches when memory pressure is trending upward, flattening the reclamation curve.

### 3.4 Workload-Aware Memory Reclamation
* **The Problem:** When memory pressure enters the `CRITICAL` tier, naive OOM killers terminate the largest process, which might be a critical foreground communication pipeline.
* **AIS Action:** AIS provides a causal impact assessment to the Consent Broker and userspace supervisor, scoring which background tasks can shed memory with zero user-visible friction.

---

## 4. End-to-End Telemetry & IPC Architecture

The AIS memory policy operates over an isolated, asynchronous IPC feedback loop:

```
+----------------------------------------------------------------+
|                        KERNEL SPACE (EL1)                      |
|                                                                |
|  +---------------------+         +--------------------------+  |
|  | PageFrameAllocator  |         | Memory Pressure Monitor  |  |
|  | (16 KB Frames)      |         | (NORMAL / WARN / CRIT)   |  |
|  +----------+----------+         +------------+-------------+  |
|             |                                 |                |
|             v                                 v                |
|  +----------------------------------------------------------+  |
|  |           Telemetry Ring Buffer (SP-30 Read-Only)        |  |
|  +------------------------------------+---------------------+  |
+---------------------------------------|------------------------+
                                        | Asynchronous Read
                                        v
+----------------------------------------------------------------+
|                       USER SPACE (EL0)                         |
|                                                                |
|  +------------------------------------+---------------------+  |
|  |         AIS Memory Daemon (`userspace/ais/mem_policy`)    |  |
|  |                                                          |  |
|  |  • Evaluates moving averages & pressure trajectories     |  |
|  |  • Runs lightweight quantized linear regression model    |  |
|  |  • Formulates structured advisory recommendations        |  |
|  +------------------------------------+---------------------+  |
|                                       |                        |
|                                       | IPC `mem_hint`         |
|                                       v                        |
|  +----------------------------------------------------------+  |
|  |           Kernel Policy Validator (Clamping Engine)      |  |
|  |                                                          |  |
|  |  [VERIFY: Bounded?] --> [VERIFY: Capability?] --> [APPLY]  |  |
|  +----------------------------------------------------------+  |
+----------------------------------------------------------------+
```

### 4.1 Telemetry Ingestion Schema
The kernel telemetry buffer publishes read-only snapshots every 500 ms:
```rust
#[repr(C)]
pub struct MemoryTelemetrySnapshot {
    pub uptime_seconds: u64,
    pub total_16k_frames: u32,
    pub free_16k_frames: u32,
    pub slab_allocated_bytes: u32,
    pub pressure_tier: u8, // 0: Normal, 1: Moderate, 2: Critical
    pub alloc_velocity_frames_per_sec: i32,
    pub page_fault_count_delta: u32,
}
```

### 4.2 In-Kernel Advisory Clamping Engine
When the AIS daemon issues an advisory IPC hint, the kernel enforces hard bounds:
1. **Quota Ceiling:** Pre-warmed pools may consume no more than **$8\text{ MB}$** ($512$ frames) or **$5\%$ of free RAM**, whichever is lower.
2. **Rate Limiting:** A maximum of one advisory update is accepted every 2,000 ms.
3. **Preemption Immunity:** Advisory processing runs at the lowest kernel priority class (`Batch`) and is aborted instantly if interactive or realtime tasks demand CPU cycles.

---

## 5. Value Proposition: AIS vs. Conventional Deterministic Algorithms

| Scenario | Conventional Deterministic Algorithm | AIS-Assisted Policy Layer | Measurable Benefit |
|---|---|---|---|
| **App Cold-Start** | Demands 16 KB frames on demand; zeroing delays main thread by 40–120 ms. | Pre-warms zeroed 16 KB frames 500 ms before UI launch based on intent cues. | Eliminates launch frame-drops ($0\text{ ms}$ allocation pause). |
| **Slab Fragmentation** | Fixed slab partitions; causes OOM if 1 KB slots fill while 256 B slots sit empty. | Proactively adjusts slab partition ratios based on historical usage profiles. | Reduces microkernel heap fragmentation by up to 25%. |
| **Memory Pressure** | Hard threshold trigger (e.g. 90% full); sudden aggressive cache discarding. | Detects rate of rise ($d(\text{RAM})/dt$) and gently paces cache flushes early. | Smooths CPU spikes and prevents UI stutter. |
| **Camera Burst** | Stutters or drops frames while waiting for contiguous frame reclamation. | Pre-allocates $32\text{ MB}$ L2 block mapping upon camera intent detection. | Sustained 60 FPS zero-latency capture. |

---

## 6. Verification and Acceptance Criteria

1. **Security Isolation:** Automated penetration tests assert that sending arbitrary inputs to `mem_hint` cannot allocate memory exceeding the kernel quota ceiling or corrupt any page table.
2. **Zero Hot-Path Overhead:** Benchmarks confirm that `alloc_frame()` execution time with the AIS daemon running is identical ($\pm 1\%$) to `alloc_frame()` with the daemon killed.
3. **Absence Robustness:** If the AIS daemon crashes or is terminated, the kernel continues deterministic operation without deadlocks, leaks, or degradation.
4. **Bounded Memory Footprint:** The AIS memory model binary and working state must not consume more than **$16\text{ MB}$** of RAM total.


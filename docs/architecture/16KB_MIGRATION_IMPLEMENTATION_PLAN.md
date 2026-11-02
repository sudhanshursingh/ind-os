# 16 KB Native Memory Architecture Migration & Implementation Plan

**Document ID:** INDOS-PLAN-MEM-16K  
**Version:** 1.0.0.0  
**Date:** 2026-11-01  
**Author:** Principal Operating System Engineer & Repository Architecture Lead  
**Standard:** Rules N-01, N-02, N-03, N-04, N-06, N-07, N-08, N-09, N-10, N-12, N-13  
**Status:** Approved Engineering Implementation Plan (Founder Mandate)

---

## 1. Executive Summary & Purpose

This implementation plan defines the complete engineering roadmap for finalizing and validating Ind OS's native **16 KB memory architecture** across the kernel, toolchain, hardware drivers, and user-space execution environments.

### 1.1 Guiding Principles
* **Preservation of Existing Work:** Existing 16 KB modifications in `kernel/src/mm/page_table.rs`, `kernel/src/mm/frame.rs`, and linker scripts are ratified as the baseline.
* **Deterministic Phasing (Rule N-07):** The migration is executed in discrete, testable phases. Each phase concludes with automated test validation and verifiable evidence.
* **Dual-Granule Target:** The target architecture is **Architecture B (Dual-Granule: 16 KB Kernel / 4 KB Userspace)** as the preferred model, with **Architecture C (Uniform 16 KB with Sub-Page Slabs)** as the immediate contingency fallback.

---

## 2. Phased Engineering Execution Roadmap

```
+-------------------------------------------------------------------------------+
| PHASE 1: Build & Toolchain Alignment                                          |
| • Pinned rustflags (-z max-page-size=16384)                                    |
| • Boot header flags (0x0c for 16KB ARM64 Linux header)                        |
| • Qualcomm ABL boot image packager verification                               |
+---------------------------------------+---------------------------------------+
                                        |
                                        v
+-------------------------------------------------------------------------------+
| PHASE 2: Kernel Memory Management Core Solidification                         |
| • PageTableManager16K: 11-bit radix, 2048 entries, L2 32MB block descriptors  |
| • Physical PageFrameAllocator: 16 KB frames, INV-MEM-003 double-free audit    |
| • Higher-Half split: TTBR1_EL1 setup with TG1 = 16 KB                         |
+---------------------------------------+---------------------------------------+
                                        |
                                        v
+-------------------------------------------------------------------------------+
| PHASE 3: Sub-Page Slab Allocator Architecture                                 |
| • Slab pools (32B, 64B, 128B, 256B, 512B, 1KB, 2KB, 4KB, 8KB)               |
| • Zero-waste sub-allocation of 16 KB physical frames                          |
| • Capability isolation boundary verification                                  |
+---------------------------------------+---------------------------------------+
                                        |
                                        v
+-------------------------------------------------------------------------------+
| PHASE 4: Dual-Granule Userspace Engine (Architecture B)                       |
| • PageTableManager4K: 9-bit radix, 512 entries, TTBR0_EL1 with TG0 = 4 KB     |
| • Shared-memory translation: 1x 16KB kernel frame <-> 4x 4KB user pages       |
| • Process context switch: TTBR0 swap with user ASID                           |
+---------------------------------------+---------------------------------------+
                                        |
                                        v
+-------------------------------------------------------------------------------+
| PHASE 5: Hardware & Device Handoff Verification (Moto G60)                    |
| • Early assembly capability probe (ID_AA64MMFR0_EL1)                          |
| • QUPv3 GENI I2C (0x00A8_8000) & TLMM GPIO (0x0340_0000) 16 KB mapping        |
| • SimpleFB 32 MB Framebuffer L2 Block Mapping validation                      |
+---------------------------------------+---------------------------------------+
                                        |
                                        v
+-------------------------------------------------------------------------------+
| PHASE 6: AIS Advisory Interface Integration                                   |
| • Read-only memory pressure telemetry ring buffer (SP-30)                     |
| • mem_hint advisory IPC channel & in-kernel deterministic clamping engine     |
+-------------------------------------------------------------------------------+
```

---

## 3. Detailed Work Breakdown by Phase

### Phase 1: Build & Toolchain Alignment
* **Task 1.1:** Verify `kernel/.cargo/config.toml` contains:
  ```toml
  rustflags = [
      "-C", "link-arg=-Lkernel",
      "-C", "link-arg=-Tlinker.ld",
      "-C", "link-arg=-nostdlib",
      "-C", "link-arg=-z",
      "-C", "link-arg=max-page-size=16384",
  ]
  ```
* **Task 1.2:** In `kernel/src/arch/aarch64/boot.s`, verify ARM64 kernel header flags:
  ```assembly
  .quad 0x0c /* flags: 16KB page, little endian, any physical placement */
  ```
* **Task 1.3:** Verify `tools/package_boot_image.py` packages the resulting 16 KB aligned binary into Qualcomm ABL header format v2 without padding truncation.

### Phase 2: Kernel Memory Management Core Solidification
* **Task 2.1:** Implement clean 16 KB table translation in `kernel/src/mm/page_table.rs`:
  * Root table Index: `(virt >> 47) & 0x1` (1-bit L0 table holding 2 entries).
  * L1 Index: `(virt >> 36) & 0x7FF` (11 bits, 2048 entries).
  * L2 Index: `(virt >> 25) & 0x7FF` (11 bits, 2048 entries).
  * L3 Index: `(virt >> 14) & 0x7FF` (11 bits, 2048 entries).
  * Page Offset: `virt & 0x3FFF` (14 bits).
* **Task 2.2:** Implement L2 Block Mapping support (`PTE_BLOCK` at Level 2 mapping $32 \text{ MB}$).
* **Task 2.3:** Map Qualcomm SM7150 DRAM (`0x8000_0000 .. 0x8800_0000`, 128 MB) using 4 Level 2 Block Descriptors.
* **Task 2.4:** Map SimpleFB Framebuffer (`0x9C00_0000 .. 0x9E00_0000`, 32 MB) using 1 Level 2 Block Descriptor.
* **Task 2.5:** Configure `TCR_EL1` with `TG1 = 0b01` (16 KB), `T1SZ = 16` (48-bit Upper VA).

### Phase 3: Sub-Page Slab Allocator Architecture
* **Task 3.1:** Implement `SlabCache` in `kernel/src/mm/slab.rs`:
  * Sized classes: 32 B, 64 B, 128 B, 256 B, 512 B, 1 KB, 2 KB, 4 KB, 8 KB.
  * Backing store: Allocates discrete 16 KB physical frames from `FRAME_ALLOCATOR`.
  * Intrusive free lists inside the frame header.
* **Task 3.2:** Sub-allocation guarantees: Requests for 1 KB consume exactly 1 KB of slab storage. A single 16 KB frame serves sixteen 1 KB objects.
* **Task 3.3:** Protection invariant: Sub-page objects residing within the same 16 KB frame cannot be isolated by MMU page faults; they are strictly restricted to identical security domains (kernel objects).

### Phase 4: Dual-Granule Userspace Engine (Architecture B)
* **Task 4.1:** Maintain `PageTableManager4K` in `kernel/src/mm/page_table_4k.rs`:
  * 4-level translation walk with 9-bit index radix (512 entries per table).
  * Allocates 4 KB user tables via a dedicated 4 KB slab pool.
* **Task 4.2:** Configure `TCR_EL1` with `TG0 = 0b00` (4 KB), `T0SZ = 16` (48-bit Lower VA).
* **Task 4.3:** Implement Cross-Granule Grant Transfer:
  * When EL1 transfers a shared buffer to EL0, the physical memory is 16 KB aligned.
  * The kernel maps it as four contiguous 4 KB pages in the user's `TTBR0_EL1` address space.
* **Task 4.4:** Context switch: Write user root table address and process ASID to `TTBR0_EL1`. `TTBR1_EL1` is untouched.

### Phase 5: Hardware & Device Handoff Verification (Moto G60)
* **Task 5.1:** Add early assembly hardware probe in `boot.s` reading `ID_AA64MMFR0_EL1`.
* **Task 5.2:** Verify peripheral MMIO mappings for Qualcomm SM7150:
  * QUPv3 SE6 I2C1 (Touch): `0x00A8_8000 .. 0x00A8_C000` (1 frame).
  * TLMM GPIO: `0x0340_0000 .. 0x03A0_0000` (384 frames).
  * UFS Host Controller: `0x01D8_4000 .. 0x01D8_8000` (1 frame).
* **Task 5.3:** Validate boot animation and interactive shell event loop under 16 KB MMU.

### Phase 6: AIS Advisory Interface Integration
* **Task 6.1:** Connect `MemoryTelemetrySnapshot` ring buffer in `kernel/src/telemetry/`.
* **Task 6.2:** Implement kernel-side clamping engine for `mem_hint` IPC calls.
* **Task 6.3:** Verify that terminating or corrupting the AIS daemon causes zero kernel degradation.

---

## 4. Test Matrix & Acceptance Criteria

| Phase | Test Identifier | Test Execution Command | Success Criteria |
|---|---|---|---|
| **Phase 1** | `TEST-16K-BLD-01` | `cargo check --target aarch64-unknown-none` | Builds clean, exit 0, zero warnings. |
| **Phase 1** | `TEST-16K-BLD-02` | `INDK_PLATFORM=hanoip cargo check --target aarch64-unknown-none` | Builds clean for Moto G60, exit 0. |
| **Phase 1** | `TEST-16K-ELF-01` | `readelf -l kernel/target/aarch64-unknown-none/debug/indk` | All `LOAD` segments aligned to `0x4000` ($16\text{ KB}$). |
| **Phase 2** | `TEST-16K-MMU-01` | `python3 ci/verify_sp10.py` | Translation tables, NULL trap, PXN/UXN verified. |
| **Phase 2** | `TEST-16K-BLK-01` | Kernel diagnostic log | 32 MB framebuffer mapped via Level 2 Block Descriptor. |
| **Phase 3** | `TEST-16K-SLAB-01`| In-kernel unit test | 1 KB allocations served from slab; 16 allocations fit in 1 frame. |
| **Phase 4** | `TEST-16K-DUAL-01`| Context switch benchmark | TTBR0 swap occurs without modifying TTBR1; ASID isolated. |
| **Phase 5** | `TEST-16K-HW-01`  | Moto G60 Boot Test | Device boots to interactive shell; cold-boot animation plays smoothly. |
| **Phase 6** | `TEST-16K-AIS-01` | Telemetry fuzzing test | AIS advice clamped to 5% free RAM limit; zero hot-path delay. |

---

## 5. Contingency & Fallback Strategy

* **Primary Path (Architecture B):** Dual-Granule (16 KB Kernel `TTBR1` + 4 KB Userspace `TTBR0`).
* **Fallback Trigger:** If maintaining two concurrent translation table managers (4K and 16K) introduces unacceptable complexity in userspace ELF loading during Sprint SP-11, the architecture immediately pivots to:
* **Fallback Path (Architecture C):** Uniform **16 KB Kernel + 16 KB Userspace** translation granule, supported by high-performance sub-page slab allocators in `libindus` and the kernel heap.
* **Guaranteed Preservation:** Under no circumstances will the kernel translation granule be reverted to 4 KB. The 16 KB kernel architecture remains permanent.


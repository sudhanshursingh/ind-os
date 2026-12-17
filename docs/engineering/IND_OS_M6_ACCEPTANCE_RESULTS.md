# IND OS — M6 SMP & Parallel Runtime Acceptance Results

- **Verification Date:** `2026-12-16`
- **Commit Baseline:** `81d3e05` (`main`) + M0..M6 + BT-01 working tree
- **Protected Baseline Audit:** `git diff --stat -- kernel/src/drivers/{geni_spi,ilitek_tddi,touch_controller_core,ufs_hanoip}.rs` returned empty (`0` lines modified vs `29e34ad` and `c98fa6d`).

---

## 1. Static Checks, CI Gates & Dual-Target Builds

| Command | Scope | Result |
| :--- | :--- | :--- |
| `make check` | Kernel (`virt` + `hanoip`) & workspace check | **PASS** (0 errors, 0 warnings) |
| `make perf-check` | SP-67 zero-heap render & `perf_budget::tests` | **PASS** (`3/3` unit tests + static scan + `aarch64-unknown-none`) |
| `python3 ci/verify_dual_granule.py` | 16K/4K TCR, MIDR errata, dual-target build | **PASS** (all checks + `virt` & `hanoip` exit 0) |
| `make kernel` | EL0 `.indbin` payloads + QEMU `virt` kernel | **PASS** |
| `make kernel-hanoip` | SM7150/Moto G60 DRAM layout + boot image packaging | **PASS** (`Kernel 0x80080000..0x80400000` [3,096,576 B] `[OK]`, `DTB 0x81F00000..0x81F54000` [343,054 B] `[OK]`) |

### Packaged `hanoip` Artifacts
- `target/indos-hanoip-boot.img` (`3,444,736 B` / `3.29 MB`), SHA-256: `b548f46f245c28b7ffe52d6b59822a76d55238a1878c33c065973a220a4ab251`
- `target/indos-hanoip-boot-v3.img` (`3,100,672 B` / `2.96 MB`), SHA-256: `360ae5868bd275ffa746f1c8b760ba7dd9bd940c2de5e8ed619b88a963f65299`
- `target/indos-hanoip-vendor_boot.img` (`348,160 B` / `0.33 MB`), SHA-256: `ce5bd85a9bf665b8ac3e24830f70df9da735b6a68de73bf3b7df27a911e39e77`

---

## 2. QEMU `virt` ARM64 Multicore Verification Matrix (`./tools/run_qemu.sh`)

All five QEMU hardware configurations exited cleanly (`exit=0`) with zero `[PANIC]`, zero `[LOCK-RANK]` violations, and all M4/M5/M6 verification stages passing:

| Configuration | Topology & PSCI | Stage 164 (Topology/PSCI) | Stage 165 (Bidirectional SGI / TLB / ASID) | Stage 166 (Parallel EL0) | Stages 152, 155, 162, 163 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `--smp 1 --machine virt,gic-version=2` | `discovered=1, online=1, failed=0, mask=0x01, HVC(v1.1)` | **PASS** | Skipped gracefully (`1` core) | Skipped gracefully (`1` core) | **ALL PASS** (`M4: reaped=4, switches=45`; `M5: reaped=2, switches=49, leaks=0`) |
| `--smp 2 --machine virt,gic-version=2` | `discovered=2, online=2, failed=0, mask=0x03, HVC(v1.1)` | **PASS** | **PASS** (`rx0=1, acks=1, rollovers=2->3`) | **PASS** (`CPU 0 0x80000000 & CPU 1 0x80000001, barrier=0xcafe0001/0xcafe0002, leaks=0`) | **ALL PASS** (`M4: reaped=4, switches=40`; `M5: reaped=2, switches=42, leaks=0`) |
| `--smp 4 --machine virt,gic-version=2` | `discovered=4, online=4, failed=0, mask=0x0f, HVC(v1.1)` | **PASS** | **PASS** (`rx0=3, acks=3, rollovers=2->3`) | **PASS** (`CPU 0 & CPU 1, barrier=0xcafe0001/0xcafe0002, leaks=0`) | **ALL PASS** (`M4: reaped=4, switches=42`; `M5: reaped=2, switches=45, leaks=0`) |
| `--smp 4 --machine virt,gic-version=3` (EL1) | `discovered=4, online=4, failed=0, mask=0x0f, HVC(v1.1)` | **PASS** | **PASS** (`rx0=3, acks=3, rollovers=2->3`) | **PASS** (`CPU 0 & CPU 1, barrier=0xcafe0001/0xcafe0002, leaks=0`) | **ALL PASS** (`M4: reaped=4, switches=39`; `M5: reaped=2, switches=43, leaks=0`) |
| `--smp 4 --machine virt,gic-version=3,virtualization=on` (EL2) | `discovered=4, online=4, failed=0, mask=0x0f, SMC(v1.1)` | **PASS** | **PASS** (`rx0=3, acks=3, rollovers=2->3`) | **PASS** (`CPU 0 & CPU 1, barrier=0xcafe0001/0xcafe0002, leaks=0`) | **ALL PASS** (`M4: reaped=4, switches=45`; `M5: reaped=2, switches=48, leaks=0`) |

---

## 3. Host Regression Test Suites (After Final Edit)

Note: Global allocator/ASID/rank host suites (`m6_smp_host_test`, `m4_el0_foundation_test`, `m3_memory_scalability_test`, `m2_memory_recovery_test`) share process-global statics and were executed with `--test-threads=1` (`INDK_PLATFORM=virt`).

| Suite | Result | Notes |
| :--- | :--- | :--- |
| `tools/m6_smp_host_test.rs` (`--test-threads=1`) | **63 passed; 0 failed** | Covers DTB topology/PSCI, 4-thread OS concurrency stress, spinlock ranks, shootdowns, ASID rollover |
| `tools/m4_el0_foundation_test.rs` (`--test-threads=1`) | **96 passed; 0 failed** | Syscall ABI, CoW, SHM, IPC, CDT revocation, idle |
| `tools/m3_memory_scalability_test.rs` (`--test-threads=1`) | **95 passed; 0 failed** | 6 GiB multi-zone DRAM, 4 KiB subframes, CoW, 8/16-bit ASID rollover, OOM *(3 failed if run multi-threaded due to shared global statics)* |
| `tools/m2_memory_recovery_test.rs` (`--test-threads=1`) | **44 passed; 0 failed** | Heap alignment/growth, slab ownership, reap queue, INDBIN *(2 failed if run multi-threaded due to shared global statics)* |
| `tools/m1e_cpu_errata_host_test.rs` | **4 passed; 0 failed** | MIDR/REVIDR/MPIDR decoding & BBM errata |
| `tools/m1d_gic_sre_host_test.rs` | **9 passed; 0 failed** | GICv3 SRE/EL2/PPI resolution |
| `tools/m1c_sync_host_test.rs` | **6 passed; 0 failed** | Lock-rank ordering & IRQ-save reentry checks |
| `tools/m1b_panic_ramoops_test.rs` | **6 passed; 0 failed** | Boot DTB checks & panic/ramoops persistence |
| `tools/exception_context_host_test.rs` | **8 passed; 0 failed** | Exception register preservation & offsets |
| `tools/diagnostics_host_test.rs` | **13 passed; 0 failed** | Ring logger & USB DWC3 CDC descriptors |
| `tools/services_host_test.rs` | **88 passed; 0 failed** | Core kernel services & persisted stores |
| `tools/bt01_obex_transfer_test.rs` | **73 passed; 0 failed** | Bluetooth L2CAP/RFCOMM/SDP/OBEX OPP codecs & UI |
| `tools/security_spine_ui_test.rs` | **61 passed; 0 failed** | Capability/Policy/Audit/Consent UI gates |
| `kernel/src/mm/dtb.rs` (`--test`) | **23 passed; 0 failed** | DTB `/cpus`, `/psci`, `/memory`, `/reserved-memory`, GIC/timer parsing |
| **Total Host Tests** | **589 passed; 0 failed** | All 14 suites executed after final source edit |

---

## 4. Physical Motorola Moto G60 (`ZD2225QGHM`) Validation Status

- **Device Detection:** `/Users/dhan/Downloads/platform-tools/fastboot devices` detected `ZD2225QGHM	fastboot`.
- **Non-Destructive RAM Boot (`fastboot boot`):**
  - Command: `/Users/dhan/Downloads/platform-tools/fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img`
  - Output: `Sending 'boot.img' (3364 KB) OKAY [0.079s]`, `Booting OKAY [10.226s]`, `FASTBOOT_BOOT_RC=0`.
  - Post-boot check (6 s later): `fastboot devices` returned empty (phone remained booted and did not crash-reset back into fastboot).
- **Unverified Silicon Observables:** Live Kryo secondary core online count (`1..7`), per-core GICv3 redistributor SGI delivery, and live display/touch/Diagnostics readouts on `ZD2225QGHM` cannot be observed over USB while `usb_dwc3` is deferred and remain **UNVERIFIED on silicon** until directly inspected on the phone screen.

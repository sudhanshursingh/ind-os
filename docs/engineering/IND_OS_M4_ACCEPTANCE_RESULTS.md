# IND OS — M4 Acceptance Results

- **Verification Date:** `2026-12-15` (all checks run **after final source edit**)
- **Baseline:** `81d3e05` + `M0..M4` working tree
- **Hardware Honesty Statement:** All M4 checks below ran on **macOS host** and **QEMU `virt` ARM64** (`512M` / `6G`, `GICv2` / `GICv3 EL1` / `GICv3+virt EL2`). Moto G60 (`ZD2225QGHM` / `hanoip`) boot images built and checksummed cleanly, but **no physical Moto G60 silicon execution was performed**.

---

## 1. Integrated EL0 Runtime Verification on QEMU ARM64 (`[STAGE:162_M4_EL0_FOUNDATION_PASS]`)

All 4 QEMU hardware/memory configurations were executed cleanly after the final kernel edit using `QEMU_STOP_PATTERN="STAGE:162_M4_EL0_FOUNDATION_PASS"`:

| QEMU Configuration | Accounting (KiB) | EL0 Suites Passed | M4 EL0 Telemetry Highlights |
| :--- | :--- | :--- | :--- |
| `--mem 512M --machine virt,gic-version=2` | `installed=524288`, `allocatable=518512` | `STAGE:152`, `STAGE:155`, **`STAGE:162`** (`exit 0`) | 4 processes cleanly reaped, `idle_entries=+1`, `idle_wakeups=+1`, `switches=52`, `preempts=21`, `yields=9`, `caps=0_leaks`, `shm=0_leaks` |
| `--mem 6G --machine virt,gic-version=2` | `installed=6291456`, `allocatable=6280016` | `STAGE:152`, `STAGE:155`, **`STAGE:162`** (`exit 0`) | Full 6 GiB DRAM bank + `[STAGE:162_M4_EL0_FOUNDATION_PASS]` |
| `--mem 6G --machine virt,gic-version=3` (`EL1`) | `installed=6291456`, `allocatable=6280016` | `STAGE:152`, `STAGE:155`, **`STAGE:162`** (`exit 0`) | GICv3 NS Group 1 + `PPI 30` timer wakeup from `wfi` idle |
| `--mem 6G --machine virt,gic-version=3,virtualization=on` (`EL2`) | `installed=6291456`, `allocatable=6280016` | `STAGE:152`, `STAGE:155`, **`STAGE:162`** (`exit 0`) | EL2->EL1 transition + GICv3 + `[STAGE:162_M4_EL0_FOUNDATION_PASS]` |

### Behaviors Exercised Inside Live EL0 (`m4-el0-sup`, `fork_child` x2, `spawned` child)
1. **Memory & W^X:** `SYS_MMAP(0, 4096, PROT_WRITE|PROT_EXEC)` rejected (`< 0`); `SYS_MMAP(0, 8192, RW)` auto-placed and read/written across pages; `SYS_MUNMAP` verified.
2. **Safe Usercopy Bounds:** `SYS_WRITE(NULL, 16)` and `SYS_WRITE(0xFFFF_..., 16)` rejected cleanly (`< 0`, zero kernel fault/crash).
3. **Kernel Idle `wfi` + Finite Timeout Wakeup:** Blocking `SYS_NOTIFY_WAIT(..., timeout=2)` while zero runnable processes exist enters `wait_in_idle_and_dispatch()` (`wfi`), advances ticks on timer IRQ, and resumes with `ETIMEDOUT` (`idle_entries=+1`, `idle_wakeups=+1`), never triggering `-11` death.
4. **Fork CoW & Stack Isolation:** `SYS_FORK` clones parent/child data, stack, and `SYS_MMAP` pages as `PTE_COW`; Child 1 & Parent mutually mutate data/mmap/stack with zero cross-contamination.
5. **Multi-Waiter FIFO `CALL`/`REPLY` & Capability Transfer:** Child 1 (`0x101`) & Child 2 (`0x102`) queue on one endpoint (`SYS_ENDPOINT_CREATE`), delivered deterministically in FIFO order via `SYS_IPC_RECV`/`SYS_IPC_REPLY`, transferring attenuated `READ|GRANT` SHM cap.
6. **SHM Attenuation, Cross-Process CDT Revocation & Anti-ABA:** Child 1 rejected on RW `SYS_SHM_MAP(EPERM)`, succeeds on RO `SYS_SHM_MAP` and reads `0xCAFE_1234`; Parent `SYS_CAP_REVOKE` on delegated branch (`>= 2` revoked) unmaps & invalidates Child 1's handle (`SYS_SHM_MAP` & repeat revoke fail with `EBADF`) while preserving Parent's creator mapping; `SYS_SHM_UNMAP` + `SYS_CAP_DROP` clean up cleanly.
7. **`SYS_SPAWN` over `ShmObject` & Blocking `SYS_WAITPID`:** Copies child INDBIN into SHM, spawns child cleanly, collects exit code `0x42` (`66`) via `SYS_WAITPID`, and returns capability/SHM/zombie/frame counters to exact baseline.

---

## 2. Host Test & CI Matrix (Executed After Final Edit)

| Command / Test Suite | Result | Details / Notes |
| :--- | :--- | :--- |
| `make check` | **PASS (`exit 0`)** | Kernel & userspace checks across QEMU + Hanoip targets |
| `make perf-check` | **PASS (`3/3`, `aarch64 check OK`)** | Zero heap/unsafe in UI fast path (`INV-COMP-002`) |
| `python3 ci/verify_dual_granule.py` | **PASS (`exit 0`)** | 16K/4K TCR, MIDR, geometry, and dual-target builds |
| `tools/m4_el0_foundation_test.rs` (`--test-threads=1`) | **PASS (`96/96`)** | 0 warnings; covers `copy_from/to_user`, CoW, `mmap`/`munmap` W^X+quota+OOM rollback, `gen==0`/CDT, multi-waiter IPC (`64` eps), notif coalescing, SHM lifecycle/revocation, epoch `AuditLog` rotation, `PolicyEngine`/`ConsentBroker`, and 60-cycle zero-leak/zero-lock-rank endurance |
| `tools/m3_memory_scalability_test.rs` (`--test-threads=1`) | **PASS (`95/95`)** | 6 GiB DTB, 16 zones, 4K subframes, CoW, ASID rollover, OOM |
| `tools/m2_memory_recovery_test.rs` (`--test-threads=1`) | **PASS (`44/44`)** | Aligned coalescing heap, TLBI/BBM, AS lifecycle, INDBIN |
| `tools/diagnostics_host_test.rs` (`INDK_PLATFORM=qemu-virt`) | **PASS (`13/13`)** | Logger ring buffer, ramoops/persist diagnostics |
| `tools/exception_context_host_test.rs` | **PASS (`8/8`)** | AArch64 `ExceptionContext` frame & register fidelity |
| `tools/m1b_panic_ramoops_test.rs` | **PASS (`6/6`)** | Crash record integrity & warm-reboot recovery |
| `tools/m1c_sync_host_test.rs` | **PASS (`6/6`)** | IRQ-safe lock rank & RAII guard behavior |
| `tools/m1d_gic_sre_host_test.rs` | **PASS (`9/9`)** | GICv2/GICv3 SRE/EL1/EL2 matrix |
| `tools/m1e_cpu_errata_host_test.rs` | **PASS (`4/4`)** | Kryo 470 Silver/Gold MIDR/REVIDR errata checks |
| `tools/services_host_test.rs` | **PASS (`88/88`)** | All OS services incl. `telephony.rs` lifecycle |
| `tools/bt01_obex_transfer_test.rs` | **PASS (`73/73`)** | OBEX OPP + WCN3990 host loopback + Bluetooth UI |
| `tools/security_spine_ui_test.rs` | **PASS (`61/61`)** | ConsentBroker, PolicyEngine, AuditLog & UI spine |
| **Total Host Test Assertions** | **`503 / 503 PASS`** | `0` failed, `0` skipped, `0` lock-rank violations |

---

## 3. Target Packaging & Protected Baselines

### Moto G60 (`hanoip`) Candidate Build (`make kernel-hanoip`)
- **`target/indos-hanoip-boot.img`:** `3,198,976` bytes — SHA-256 `85b9d5120934bfc332b0be45a2332e5fa1d39c07b5d6437c314329f32f5793e1`
- **`target/indos-hanoip-boot-v3.img`:** `2,854,912` bytes — SHA-256 `30dff2b801481535b2c90ed65989a9a3866274185384f41c97fbde4261178a95`
- **`target/indos-hanoip-vendor_boot.img`:** `348,160` bytes — SHA-256 `ce5bd85a9bf665b8ac3e24830f70df9da735b6a68de73bf3b7df27a911e39e77`
- DRAM Geometry & DTB Validation: `Kernel [0x80080000..0x80400000)` (`2,850,816` B), `DTB [0x81F00000..0x81F54000)` (`343,054` B, valid magic `0xd00dfeed`) — `[OK]`

### Protected Baseline Integrity
- `git diff 29e34ad -- kernel/src/drivers/geni_spi.rs kernel/src/drivers/ilitek_tddi.rs kernel/src/drivers/touch_controller_core.rs` -> **empty (`0` lines changed)**
- `git diff c98fa6d -- kernel/src/drivers/ufs_hanoip.rs` -> **empty (`0` lines changed)**

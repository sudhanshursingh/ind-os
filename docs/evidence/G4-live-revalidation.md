# Gate G4 Live Revalidation Report (`SP-24..SP-31`, Live Docker QEMU `11.0.3`)

**Document ID:** `INDOS-G4-LIVE-REVAL-2026-11-28`  
**Phase:** Phase 4 — VFS, Driver Framework, SMP & HAL (`SP-24..SP-31`)  
**Policy Note (`DEBT-10`):** Purged Oct-27 `efe308b` files (`golden-boot-sp31.log`, `SP-24..31-validation.md`) were NOT restored. Revalidation executes live Docker QEMU checks against [golden-boot-g4.log](file:///Users/dhan/IndOS/docs/evidence/golden-boot-g4.log).

## 1. Live Verification Results (`G4-01..G4-08`)

1. **VFS, tmpfs & IndFS (`G4-02`, `SP-24`/`SP-25`):** Stages `62..71` pass live in QEMU: path canonicalization (`INV-VFS-002`), capability write/revoked refusal (`EPERM`, `INV-VFS-001`), IndFS WAL + CRC32C bitrot detection (`EIO`, `INV-FS-001`), and simulated unclean unmount `Fsck` journal replay (`2 replayed, 1 discarded`, `INV-FS-002`).
2. **Driver Framework & Real QEMU VirtIO-MMIO Probe (`G4-01`, `SP-26`/`SP-27`):** Stages `72..83` validate `DeviceManager` (`INV-DRV-001`), `IrqBroker` (`INV-DRV-002`), `DmaBroker` (`INV-DRV-003`), and IPC protocol (`REQ-KRN-107`). Direct MMIO scan at `PHYS_DIRECT_MAP + 0x0A00_0000` (`drivers::probe_qemu_virtio_mmio_slots`) verifies all `32` QEMU `virt` VirtIO-MMIO transport slots (`magic 0x74726976`), and attached QEMU run discovers live `virtio-blk` (`blk=1`) + `virtio-net` (`net=1`, vendor `0x554D4551`).
3. **SMP Topology, PSCI Probe & Multi-vCPU QEMU (`G4-03`, `SP-28`):** Live QEMU `HVC #0` probe verifies `PSCI v1.1` (`CPU 0 affinity_info=0`), and QEMU boots cleanly under `-smp 1`, `-smp 2`, and `-smp 4`. Stages `84..89` validate per-CPU runqueues (`INV-SMP-002`), hard affinity (`REQ-KRN-109`), and SGI IPI mailboxes (`INV-SMP-003`).
4. **OOM & Telemetry v1 (`G4-04`, `SP-29`/`SP-30`):** Stages `90..99` verify deterministic priority/badness OOM victim selection (`INV-OOM-001`), flash-swap deferral, and unprivileged userspace telemetry write rejection (`EPERM`, `REQ-KRN-113`).
5. **HAL Traits, Live `cntpct_el0` Timings & Workspace (`G4-05..G4-08`, `SP-31`):** Stages `100..104` execute `7/7` HAL conformance suite (`REQ-HAL-101/104`), bind reference drivers via HAL traits (`REQ-HAL-103`), record live `cntpct_el0` timings (boot-to-Stage102 `~278-283 ms` <= `500 ms` budget, `1000` KObject lookups `~169-177 us`, `256 KB` `MemBlockDevice` R/W+CRC32C `~142-143 MB/s`), and verify DEC-001/DEF-001/DEF-002 review minutes.

## 2. Explicit Scope Boundaries & Residual Limitations

- **IndFS Backing Store:** `fs::block::MemBlockDevice` uses a 128 KB BSS RAM backing array (`block.rs`); end-to-end DMA block I/O onto attached `virtio-blk-device` queues is not yet wired to IndFS.
- **HAL Reference Driver Hardware Mode:** `QemuVirtMmio` holds a software register array for trait testing, while physical VirtIO-MMIO slot discovery (`0x0A00_0000`) runs via `drivers::probe_qemu_virtio_mmio_slots()`.
- **Secondary CPU Boot Handshake:** `smp::CpuManager::bringup_secondary` transitions software CPU topology descriptors; `boot.s` does not yet dispatch `PSCI_CPU_ON` to bring secondary vCPU EL1 stacks online.
- **Workspace Crate Name (`G4-06`):** Root `Cargo.toml` isolates `"kernel"` cleanly from all `"userspace/*"` crates (`Rule N-01`), with `kernel/Cargo.toml` named `aarch64-indk` (rather than a separate `indk-core` package name).

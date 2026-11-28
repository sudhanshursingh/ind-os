# Ind OS — Directory and Storage Audit

**Document ID:** INDOS-AUDIT-STORAGE-001  
**Audit Date:** 2026-11-24  
**Scope:** Recursive filesystem and storage audit of all directories and large assets  

---

## 1. Directory-by-Directory Audit Register

| Directory Relative Path | Actual Purpose | Content Summary | Status / Necessity | Classification | Recommendation |
|---|---|---|---|:---:|---|
| `.` (Root) | Workspace root | Cargo.lock/toml, Makefile, Bible, README | Active workspace | **RETAIN** | Keep clean; review untracked tools & root jpeg. |
| `kernel/` | Microkernel crate | Core microkernel source & linker scripts | Active TCB | **RETAIN** | Retain microkernel core. |
| `kernel/src/userspace/` | In-kernel mock userspace | 10 duplicate service/lib modules (~2,084 lines) | Redundant | **REDUNDANT — CONFIRMED** | Remove candidate; duplicates standalone crates. |
| `userspace/` | Standalone userspace | 11 member crates (init, libindus, etc.) | Active userspace | **RETAIN** | Primary userspace workspace. |
| `ais/` | Root subsystem dir | Completely empty (0 files, 0 bytes) | Redundant | **POTENTIALLY REDUNDANT** | Subsystem is in userspace/ais/; remove or retain for future. |
| `apps/` | Root subsystem dir | Completely empty (0 files, 0 bytes) | Incomplete | **RETAIN — INCOMPLETE** | Reserved for Phase 11 standalone application binaries. |
| `ci/` | Continuous integration | 12 verification and golden comparator scripts | Active CI harness | **RETAIN** | Retain Gate G0..G5 verification test scripts. |
| `docs/` | Documentation root | Architecture, decisions, audits, evidence | Specifications | **RETAIN** | Primary technical and governance repository docs. |
| `docs/architecture/` | Architecture specs | System specifications (memory, IPC, caps) | Specifications | **RETAIN** | Retain; remove redundant symlink hcm-v1.md. |
| `docs/DECISIONS/` | Decision records | ADR-001, ADR-004, DEC-001, PEN-013 | Formal decisions | **RETAIN** | Mandatory architectural decision history. |
| `docs/audits/` | Forensic audit history | 13 audit records from Nov 1, 2026 | Audit history | **HISTORICAL — PRESERVE** | Mandatory forensic record of mock purge authorization. |
| `docs/evidence/` | Milestone evidence | 65 logs, audit markdowns, and manifests | Historical evidence | **HISTORICAL — PRESERVE** | Harmonize into root evidence/ directory. |
| `evidence/` | Monorepo evidence | 71 sprint/gate directories (G1..G8, SP-00..) | Authoritative evidence | **RETAIN** | Monorepo evidence directory mandated by Bible §8.1.1. |
| `simulator/` | Virtual device simulator | Web UI, boot_data.js (234KB), boot_stages.json (258KB) | Dev tool / synthetic | **REQUIRES FOUNDER DECISION** | Contains 561 synthetic boot log stages; evaluate retention. |
| `stock_dump/` | Hardware ground truth | 36 MB bugreport, extracted dumps, 5 empty files | Hardware reference | **HISTORICAL — PRESERVE** | Ignored by git; keep bugreport.zip, clean empty files. |
| `tools/` | Tooling & packaging | Scripts, assets, ilitek reference driver | Dev tooling | **RETAIN** | Retain packaging & flashing tools; remove broken tests. |
| `tools/hanoip_assets/` | Hardware binary assets | DTB (343KB), firmware (486KB), ramdisk (17MB) | Boot inputs | **RETAIN** | Required for Moto G60 boot image generation. |
| `tools/ilitek_driver/` | Vendor reference code | 6 C files from vendor touch driver | Reference code | **HISTORICAL — PRESERVE** | Vendor reference implementation for touch register mapping. |
| `target/` | Cargo workspace cache | Compiled objects, rlibs, incremental caches (982 MB) | Build artifacts | **REDUNDANT (Cache)** | Safe to purge via `cargo clean` to reclaim disk space. |
| `kernel/target*/` | Kernel build caches | 4 target directories totaling 831 MB | Build artifacts | **REDUNDANT (Cache)** | Safe to purge via `cargo clean` to reclaim disk space. |

---

## 2. Storage Reclamation Opportunities

| Storage Location | Current Footprint | Git Tracking | Nature of Content | Reclamation Recommendation | Potential Saving |
|---|---|---|---|---|:---:|
| `target/` | 982 MB | Ignored | Root Cargo compilation cache | Run `cargo clean` | **982 MB** |
| `kernel/target/` | 386 MB | Ignored | QEMU kernel compilation cache | Run `cargo clean` in kernel | **386 MB** |
| `kernel/target_hanoip/` | 225 MB | Ignored | Moto G60 kernel compilation cache | Run `cargo clean` in kernel | **225 MB** |
| `kernel/target_hanoip_upload/` | 167 MB | Ignored | Touch upload build cache | Delete cache dir | **167 MB** |
| `kernel/target_hanoip_diag/` | 53 MB | Ignored | MMU diag build cache | Delete cache dir | **53 MB** |
| `stock_dump/bugreport_extracted/` | 26.5 MB | Ignored | Uncompressed duplicate of bugreport.zip | Delete uncompressed duplicate | **26.5 MB** |
| `stock_dump/*.txt` (5 empty files) | 0 B | Ignored | Empty failed adb dump files | Delete 0-byte placeholders | **0 B** |
| `tools/test_firmware.rs` | 121 KB | Tracked | Broken orphaned firmware test harness | Remove candidate | **121 KB** |
| Root `.jpeg` image | 25 KB | Tracked | Unreferenced binary file at root | Founder decision / remove | **25 KB** |
| **Total Storage Reclamation Potential** | — | — | — | — | **~1.84 GB (96.8% of repo size)** |

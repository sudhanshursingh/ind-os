# Ind OS — Repository Audit Baseline

**Document ID:** INDOS-AUDIT-BASELINE-001  
**Audit Date:** 2026-11-24  
**Audit Scope:** Repository Root `/Users/dhan/IndOS`  
**Execution Environment:** Antigravity  
**Mode:** READ-ONLY — AUDIT AND REPORT ONLY  
**Auditor:** Automated Repository Auditor & Architecture Integrity Verifier  

---

## 1. Executive Summary

This baseline establishes the exact state of the Ind OS repository prior to conducting the complete redundancy, obsolescence, and Development Bible compliance audit. In strict accordance with the audit mandate, no files have been modified, deleted, moved, or renamed, and git metadata has been completely preserved.

---

## 2. Git Repository & Working-Tree State

| Baseline Metric | Observed Value | Verification Command | Notes |
|---|---|---|---|
| **Active Branch** | `main` | `git branch --show-current` | Tracking `origin/main` |
| **HEAD Commit Hash** | `efe308b31096644e7fd54edda90fdb879bc8b751` | `git rev-parse HEAD` | Authoritative working commit |
| **Commit Date** | `Thu Nov 5 03:24:32 2026 +0530` | `git log -1 --pretty=%cd` | Thu Nov 5 03:24:32 2026 +0530 |
| **Commit Message** | *refactor: purge all mock hardware drivers, fake UI theater, and synthetic sprint artifacts* | `git log -1 --pretty=%s` | Purge of mock drivers and synthetic artifacts |
| **Working Tree Status** | Clean (0 modified tracked files) | `git status --porcelain` | No uncommitted modifications |
| **Untracked Files** | 1 file (`tools/kernel_inventory.rs`) | `git ls-files --others --exclude-standard` | Ad-hoc hardware keyword scanner |
| **Git Submodules** | None (0 submodules) | `git submodule status` | Pure monorepo architecture |
| **Active Symlinks** | 2 symlinks | `find . -type l -not -path "./.git/*"` | See Section 3 |
| **Tracked Files Count** | 690 files | `git ls-files | wc -l` | Fully accounted for in Inventory |
| **Ignored Files Count** | 12032 items | `git ls-files --others -i --exclude-standard | wc -l` | Build targets, dumps, and test logs |
| **Total Filesystem Files** | 12,721 files (excluding `.git`) | `find . -not -path "./.git/*" -type f | wc -l` | Dominated by Cargo build artifacts |
| **Total Filesystem Dirs** | 949 directories (excluding `.git`) | `find . -not -path "./.git/*" -type d | wc -l` | Workspace crate structures & build caches |

---

## 3. Symlink Register

Two symlinks were identified in the repository:

1. **`./tools/qemu-run.sh` -> `run_qemu.sh`**
   - **Target:** `tools/run_qemu.sh`
   - **Type:** Relative symlink in `tools/`
   - **Purpose:** Convenience alias for running QEMU headless boot
   - **Status:** Functional duplicate entry point

2. **`./docs/architecture/hardware-compatibility-matrix-v1.md` -> `hardware-compatibility-matrix.md`**
   - **Target:** `docs/architecture/hardware-compatibility-matrix.md`
   - **Type:** Relative symlink in `docs/architecture/`
   - **Purpose:** Alias matching the filename required by Bible §8.15 / REQ-HAL-103
   - **Status:** Functional duplicate documentation entry

---

## 4. Storage & Disk Allocation

Disk consumption across the working tree totals **1.9 GB**, heavily dominated by target build directories and hardware diagnostic dumps:

| Directory / Artifact | Size on Disk | Git Tracking Status | Description & Purpose |
|---|---|---|---|
| **Whole Repository (`.`)** | **1.9 GB** | Mixed | Entire workspace footprint |
| **`.git/`** | 21 MB | Metadata | Git version history, refs, and packfiles |
| **`target/`** | 982 MB | Ignored (`.gitignore`) | Root Cargo workspace build cache |
| **`kernel/target/`** | 386 MB | Ignored (`.gitignore`) | QEMU virt kernel target build cache |
| **`kernel/target_hanoip/`** | 225 MB | Ignored (`.gitignore`) | Qualcomm SM7150 (Moto G60) kernel build cache |
| **`kernel/target_hanoip_upload/`** | 167 MB | Ignored (`.gitignore`) | Touch firmware upload kernel build cache |
| **`kernel/target_hanoip_diag/`** | 53 MB | Ignored (`.gitignore`) | MMU diagnostic kernel build cache |
| **`stock_dump/`** | 36 MB | Ignored (`.gitignore`) | Stock Moto G60 bugreports, dmesg, and sysfs dumps |
| **`tools/hanoip_assets/`** | 18 MB | Partial (some ignored) | Device tree, firmware binary blobs, and stock ramdisk |
| **Actual Source & Docs** | ~15 MB | Tracked | Pure source code, specifications, and evidence |

---

## 5. Primary Authority Document Baseline

The single source of truth (SSOT) governing all architectural, functional, non-functional, security, and repository requirements is:

* **File:** `/Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md`
* **Internal Header Version:** `1.1.0.0`
* **Internal Date:** `2026-10-27`
* **Internal Status:** `RATIFIED — GATE G10 AUDIT PASSED & RATIFIED; PHASE 11 (PRIMARY APPLICATIONS) AND PHASE 12 (BETA & v1.0 STABLE) ROADMAP ACTIVATED.`
* **File Size:** 188,206 bytes (2,301 lines)
* **Cryptographic Hash (SHA-256):**
  ```text
  72cad4a7cf00a2cd75564cb3aa72155f988d33d7b4cf5340106de7383621fef8
  ```

---

## 6. Audit Scope & Inaccessible Paths

* **Audited Root:** `/Users/dhan/IndOS`
* **Audited Subdirectories:**
  - `kernel/` (Microkernel source, architecture, drivers, memory manager, linker scripts)
  - `userspace/` (All 11 userspace crates: init, libindus, devmgr, shell, logd, store, edit, testsuite, ais, net, ux)
  - `ci/` (Verification scripts, cold-boot matrix, golden log comparator, test runner)
  - `docs/` (Architecture specs, decisions, audits, RFCs, evidence)
  - `evidence/` (Gate and sprint evidence packs G1..G8, SP-00..SP-62)
  - `simulator/` (Virtual device web simulator assets)
  - `tools/` (Packaging scripts, flashing scripts, firmware converters, stock extractors)
  - `ais/` and `apps/` (Top-level directories)
  - `stock_dump/` (Hardware analysis dumps)
* **Inaccessible Paths:** **NONE.** Full read permissions were available across all files and directories.

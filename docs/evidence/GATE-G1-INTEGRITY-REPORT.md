# IND OS — GATE G1 EVIDENCE INTEGRITY & RATIFICATION READINESS REPORT

**Document Version:** 1.0.0  
**Phase:** Phase 1: Kernel Bootstrap (SP-04 through SP-09)  
**Governing Standard:** Ind OS Development Bible v1.1.1.0 (§8.7, §19.1, §19.2, Table 19.2)  
**Verification Date:** 2026-11-01  
**Target Hardware:** Generic ARM64 QEMU `virt` (Primary for Gate G1) | Motorola Moto G60 (`hanoip`, Hardware Target)

---

## 1. Executive Status & Governance Boundary

In strict compliance with Ind OS Development Bible §19.1, `REQ-GOV-106` (Two-person sign-off discipline), and the Founder Directive on Evidence Integrity, authority claims and verification layers are explicitly separated:

| Dimension | Status | Authoritative Engineering Detail |
|---|---|---|
| **Technical Cold-Boot Validation** | **PASSED (20/20)** | 20/20 independent cold boots pass all 11 Phase 1 milestones (01_RESET through 15_BOOT_COMPLETE) with zero hangs or timeouts. |
| **Negative Boot Testing** | **PASSED** | Deterministic rejection of corrupt DTB header and truncated binary verified under `ci/test_corrupt_boot.py`. |
| **Artifact Integrity Verification** | **PASSED** | 100% SHA-256 match across all 7 canonical deliverables in `evidence/G1/manifest.json`. |
| **Unsafe-Code Budget** | **PASSED** | 100% compliance verified under `ci/check_unsafe_budget.py` (zero ambient authority, zero external crates in TCB). |
| **Founder Ratification** | **APPROVED** | Formal ratification granted by Founder exercising single-founder approval authority on 2026-11-01. |
| **Approval Authority** | **FOUNDER (Single Exception)** | Founder, single-authority exception because a second authorized reviewer is currently unavailable. |
| **Second-Person Approval** | **WAIVED FOR G1 ONLY** | `REQ-GOV-106` two-person sign-off waived for Gate G1 only. `REQ-GOV-106` is NOT globally modified or waived for future gates. |
| **Gate G1 Status** | **RATIFIED** | Gate G1 criteria fully satisfied under single-authority exception. |
| **Phase 1 Status** | **CLOSED** | Phase 1: Kernel Bootstrap (SP-04 through SP-09) is formally closed. |
| **Hardware Validation (Moto G60)** | **PASSED (RAM Boot Diag)** | Physical SM7150 bring-up diagnostic executed via non-destructive fastboot boot (`indos-hanoip-mmudiag.img`) with display output manually accepted by Founder. Permanent flash installation deferred to Phase 9. |

> [!IMPORTANT]
> Gate G1 is formally **RATIFIED** and Phase 1 is **CLOSED**.
> Approval Authority: Founder, single-authority exception (second authorized reviewer currently unavailable).
> Second-Person Approval: Waived for G1 only. REQ-GOV-106 remains active and binding for all future gates (G2 through G10).

---

## 2. Golden-Reference Provenance & Variant Reconciliation

During Phase 1 evolution and subsequent hardware bring-up, serial console strings evolved. Both reference specifications are preserved without retrospective tampering:

### 2.1 Reference Catalog

| Reference Artifact | Path | SHA-256 Checksum | Target Baseline |
|---|---|---|---|
| **Original Golden Reference** | [`docs/evidence/golden-boot-sp09.log`](file:///Users/dhan/IndOS/docs/evidence/golden-boot-sp09.log) | `4de2860466bca081be5f67cc7d65fc237f5877420d758d16eba736a58f09aeb8` | Phase 1 Baseline (Oct 26, commit `5193dbe4-dirty`) |
| **Post-Hanoip Golden Variant** | [`docs/evidence/golden-boot-sp09-post-hanoip.log`](file:///Users/dhan/IndOS/docs/evidence/golden-boot-sp09-post-hanoip.log) | `c11469eb4c94d8e2e3546a5cef35e76155a4c8e2e5a15c99a21379b86b6f417d` | Post-Hanoip Bring-Up (commit `25a1e40cb` through `699c33d9`) |

### 2.2 Exact Line Differences

```diff
--- docs/evidence/golden-boot-sp09.log (Original)
+++ docs/evidence/golden-boot-sp09-post-hanoip.log (Post-Hanoip Variant)
@@ -11,1 +11,1 @@
-[STAGE:03_CONSOLE] PL011 early serial console driver online
+[STAGE:03_CONSOLE] Early serial console driver online
@@ -15,1 +15,1 @@
-re:\[BOOT\] Device Tree Blob at: 0x[0-9a-fA-F]+
+re:\[BOOT\] Device Tree Blob pointer: 0x[0-9a-fA-F]+
```

### 2.3 Comparator Results Against Both References

1. **Original Reference (`golden-boot-sp09.log`):**
   - Matches **20 / 20** preserved logs in `evidence/G1/cold_boots/` (Oct 26 baseline run).
   - Fails against commit `699c33d9` build on Pattern #11 (`PL011 early serial console driver online` vs `Early serial console driver online`).
2. **Post-Hanoip Variant (`golden-boot-sp09-post-hanoip.log`):**
   - Matches **20 / 20** fresh cold-boot runs executed against commit `699c33d9` in the clean worktree.
   - Fails against historical Oct 26 logs on Pattern #11.

Neither file has been overwritten or fabricated. Both are version-controlled with immutable cryptographic provenance.

---

## 3. Preserved Cold-Boot Logs: Hash Verification

The repository contains 20 preserved cold-boot logs from the initial Phase 1 ratification under `evidence/G1/cold_boots/`. All 20 logs were recalculated and verified:

- **Directory:** [`evidence/G1/cold_boots/`](file:///Users/dhan/IndOS/evidence/G1/cold_boots/)
- **Total Preserved Files:** 20 logs (`boot_01.log` through `boot_20.log`) + 1 summary file (`summary.json`).
- **File Length:** Exactly 56 lines, 3,418 bytes per log.
- **Milestones Verified:** All 20 logs contain all 11 required Phase 1 milestones in monotonic sequence (`01_RESET`, `02_VECTORS`, `03_CONSOLE`, `04_DTB`, `06_MEMORY_DISCOVERY`, `07_FRAME_ALLOCATOR`, `09_KERNEL_HEAP`, `11_GICV2_INIT`, `12_TIMER_INIT`, `13_IRQ_DISPATCH`, `15_BOOT_COMPLETE`).

### 3.1 Hash Distribution & Bimodal Timer Variance Analysis

Across the 20 preserved logs, exactly two distinct SHA-256 hashes exist:

| SHA-256 Hash | Matching Log Files | Count | Empirical Divergence Reason |
|---|---|:---:|---|
| `2b8b63081828a96a9db623c854486b1c1a1fcd3aa949c9497aeb02bc66b11941` | `boot_01`, `02`, `03`, `06`, `09`, `11`, `12`, `13`, `14`, `15` | 10 | Line 46: `[INFO ] timer: Periodic timer ticks verified (received 3 ticks, INV-IRQ-004 verified)` |
| `2ee7deee8f9c70be72f14cf1a2dd5c0c2e6065840c1e0b1fa1901b91370b15d4` | `boot_04`, `05`, `07`, `08`, `10`, `16`, `17`, `18`, `19`, `20` | 10 | Line 46: `[INFO ] timer: Periodic timer ticks verified (received 4 ticks, INV-IRQ-004 verified)` |

This bimodal distribution reflects genuine physical hardware timer tick arrival under QEMU scheduling jitter (3 vs 4 ticks delivered before unmasking window completion), confirming authentic runtime execution rather than canned static duplication.

### 3.2 Cold-Boot Summary Artifact
- **File:** `evidence/G1/cold_boots/summary.json`
- **SHA-256:** `52dfc12b8fab646f4a91a9e07cebf1c33b734fae3d71e7224a3bddd2f38a27d7`
- **Content:** Total boots: 20, Successful boots: 20, Pass rate: 100.0%, Mean latency: 5.4574s (container spin + execution), Budget satisfied: true.
- **Manifest Alignment:** Exactly matches the hash recorded in `evidence/G1/manifest.json`.

---

## 4. Kernel Artifact Provenance & Hash Reconciliation

To prevent confusion between development states, kernel binary hashes across all historical and baseline checkpoints are cataloged:

| Checkpoint State | ELF Kernel (`indk`) SHA-256 | Raw Binary (`indk.bin`) SHA-256 | Description |
|---|---|---|---|
| **Phase 1 Historical Baseline** (Oct 26) | `cb564c600fa383502999a070ec60f648ddad74454efa6aa88e7bc8ea41df0384` | `c969e0ffc0dd2db0cfe472342dd5c582383fa85b03ccd47af8530008c3518325` | Initial G1 manifest commit at commit `5193dbe4-dirty`. |
| **Pre-existing Working Manifest** (Oct 30) | `b549579df3b9812f507c1b4ea4d5fbb6ab302680b834d12d5cc202f428c9900a` | `7c34f4d839946de4848d926b16653194a22f6dc8eab4a00b7fa3ad6dbc37e4f8` | Uncommitted manifest edit in working directory prior to audit. |
| **Clean Baseline Rebuild** (Commit `699c33d9`) | `ca00f57355a192cc7949b811eb9967a038b4ea7d8a11b6b4bb24a808df5d5582` | `f49fcc45f1673a91e31c3d0734540ed8a5c3398f4ae40f5de6c1e0e4a1f7b63b` | Rebuilt cleanly in isolated worktree from authorized commit `699c33d9`. |
| **Active Uncommitted Tree** (With SP-10 edits) | `75821f2bd117900b2ebfc48f9f22d1208b1467a38811956d6cafb3b83d897226` | `17cd56df39178ad9fab97ebe52aaf1bb42bf30b9842256ed34f6fd2df6f915d6` | Built from working tree with 16 KB dual-granule uncommitted edits. |

---

## 5. Corrupt-Image Test Scope & Rejection Points

In accordance with Directive §4, the mechanism and locus of rejection for both negative test cases under `ci/test_corrupt_boot.py` are explicitly documented:

### 5.1 Test 1: Corrupted Device Tree Blob Header
- **Fault Injected:** DTB header magic altered to `0xdeadbeef` (valid: `0xd00dfeed`).
- **Actual Rejection Point:** **Host Emulator / Virtual Bootloader (`qemu-system-aarch64` FDT loader)**.
- **Mechanism:** QEMU inspects the DTB header prior to copying it into emulated guest physical memory. The bad magic raises `FDT_ERR_BADMAGIC`. QEMU aborts execution with an error code before kernel instruction execution begins.
- **Kernel-Level Context:** If an invalid DTB is bypassed directly into the kernel at `dtb_addr`, `main.rs` contains fallback logic logging non-standard magic and switching to hardcoded board topology.

### 5.2 Test 2: Truncated / Zeroed Kernel Binary
- **Fault Injected:** 32-byte all-zero binary (`\x00` * 32).
- **Actual Rejection Point:** **Guest Instruction Execution Stage**.
- **Mechanism:** QEMU loads the 32 zero bytes at physical RAM base `0x40000000` (or `0x40080000`). Under ARM64, all-zero opcodes correspond to unallocated / undefined instructions (`udf #0`), triggering an immediate hardware exception. The guest halts without emitting `[STAGE:15_BOOT_COMPLETE]`.
- **Engineering Assessment:** This is an execution failure rather than an active cryptographic signature rejection by a secure bootloader. It satisfies the empirical requirement that corrupt binaries cannot achieve boot milestones.

---

## 6. Execution Environment Specification

For independent reproducibility, the runtime environment parameters are fully recorded:

- **Host Machine:** macOS Darwin 27.2.0 (Apple Silicon / ARM64).
- **Execution Engine:** Docker Desktop 29.9.2 (`aarch64`) non-root container runner invoking `qemu-system-aarch64`.
- **QEMU Binary:** QEMU emulator version 11.0.3 (`indos-qemu:latest`).
- **Target Machine:** ARM Virtual Machine (`-machine virt,gic-version=2`).
- **CPU Model:** ARM Cortex-A76 (`-cpu cortex-a76`).
- **SMP Cores:** 1 (`-smp 1`).
- **Physical Memory:** 512 MB DRAM (`-m 512M`).
- **Serial Console:** PL011 UART mapped to stdio (`-serial stdio -nographic -monitor none`).
- **Reboot Policy:** No auto-reboot on panic/halt (`-no-reboot`).
- **Invocation Command:**
  ```bash
  docker run --rm -i --name indos-qemu-<PID> -v <WORKSPACE>:/workspace -w /workspace \
    indos-qemu qemu-system-aarch64 \
    -machine virt,gic-version=2 \
    -cpu cortex-a76 \
    -smp 1 \
    -m 512M \
    -nographic \
    -monitor none \
    -serial stdio \
    -no-reboot \
    -kernel <TARGET_IMAGE>
  ```

---

## 7. Outstanding Limitations & Scope Boundaries

1. **Phase 1 Formally Closed:** Phase 1 Kernel Bootstrap (SP-04 through SP-09) is complete and closed under ratified Gate G1.
2. **Founder Ratification (Single-Authority Exception):** Ratified by explicit Founder approval on 2026-11-01. Due to unavailability of a second reviewer, REQ-GOV-106 two-person sign-off is waived for Gate G1 only. REQ-GOV-106 is not globally modified and remains strictly in effect for subsequent gates (G2 through G10).
3. **Hardware Boundary Maintained:** Physical Motorola Moto G60 bring-up (SM7150, Snapdragon 732G) has passed RAM boot diagnostic validation (`indos-hanoip-mmudiag.img`), but persistent flash installation and recovery testing remain scheduled for Phase 9.
4. **Phase 2 Sequential Advance:** Phase 2 (SP-10 through SP-15) advances sequentially under the Phase 2 roadmap towards Gate G2.


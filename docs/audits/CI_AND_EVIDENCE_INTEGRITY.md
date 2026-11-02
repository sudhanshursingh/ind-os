# CI & Test Evidence Integrity Audit

**Document ID:** INDOS-AUDIT-004  
**Date:** 2026-11-01  
**Author:** Principal Operating System Engineer & Repository Integrity Auditor  
**Audit Scope:** `ci/`, `tools/run_qemu.sh`, `evidence/`, `docs/evidence/`

---

## 1. Remediation of Stale-Artifact Suppression in `ci/run_qemu_test.py`

### The Vulnerability Identified
Prior to this audit, `ci/run_qemu_test.py` contained a critical flaw in `run_test()`:
1. It did not delete preexisting `serial.log` files prior to launching `run_qemu.sh`.
2. When the runner process failed (for example, exit code `127` due to missing `qemu-system-aarch64` or stopped Docker daemon), it recorded `qemu_exit_code = 127` in `test_result.json`, but **did not return `False`**.
3. Instead, it proceeded to read the old, preexisting `serial.log` from disk, ran `compare_logs()`, and if the old log matched the golden pattern, returned `True` (`✅ PASS`).
4. This allowed all verification scripts depending on `run_qemu_test.py` to report `PASS (100% GREEN)` on hosts where QEMU had never executed.

### Remediation Applied
In [`ci/run_qemu_test.py`](file:///Users/dhan/IndOS/ci/run_qemu_test.py):
1. **Stale Log Deletion:** `if os.path.exists(serial_log): os.remove(serial_log)`.
2. **Process Exit Enforcement:**
   ```python
   if qemu_exit != 0:
       print(f"❌ FAIL: QEMU runner process exited with error code {qemu_exit}")
       # Write explicit failure record into test_result.json and return False immediately.
       return False
   ```
3. **Artifact Freshness:** The test immediately fails if `serial.log` was not produced by the current invocation.
4. **Self-Test Validation:** Validated via `python3 ci/run_qemu_test.py --self-test` (positive and negative diff tests both pass).

---

## 2. Classification of CI Verification Scripts (130 Scripts)

A full survey of all 130 `ci/verify_sp*.py` scripts established three distinct functional categories:

### Category A: Repository Integrity & Governance Guards (Legitimate)
* **Scripts:** `ci/verify_sp00.py`, `ci/verify_sp01.py`, `ci/verify_sp02.py`, `ci/verify_sp03.py`, `ci/check_commit_msg.py`, `ci/check_unsafe_budget.py`, `ci/check_zero_ambient_authority.py`.
* **Capability:**
  * Enforces monorepo directory layout and document presence.
  * Scans source code for forbidden external headers (`<linux/init.h>`, `<android/log.h>`, `<sys/cdefs.h>`).
  * Enforces git commit message REQ-ID tagging rules (Rule N-10).
  * Counts and audits `#![allow(unsafe_code)]` against the declared unsafe budget (Rule N-04).
  * Audits monotonic authority rights attenuation.
* **Integrity Status:** **100% Defensible.**

### Category B: Microkernel Subsystem & Binary Verifiers (SP-04 through SP-31)
* **Scripts:** `ci/verify_sp04.py` through `ci/verify_sp31.py`.
* **Capability:**
  * Compiles `indk` ARM64 binary.
  * Inspects binary structure (e.g. verifying `__vector_table` is strictly 2,048-byte aligned at `0x40123800` and vector entries are spaced at 128 bytes).
  * Executes `indk` under QEMU and matches boot output against golden logs.
* **Integrity Status:** **Defensible for QEMU simulation, but requires live QEMU environment.**

### Category C: Static Symbol & String Scanners (SP-32 through SP-138)
* **Scripts:** `ci/verify_sp32.py` through `ci/verify_sp138.py`.
* **Capability:**
  * Does NOT execute code or test physical hardware.
  * Reads source files as text strings and searches for keyword symbols (e.g. `Gesture`, `CAP_INPUT_SHELL`, `Wcn3990`).
  * Reads static text files in `docs/evidence/golden-boot-sp*.log` and verifies the presence of predefined strings.
* **Integrity Status:** **Misleading if used to certify sprint completion.**
* **Remediation:** These scripts must only be classified as *Deliverable Syntax Checkers*, never as proof of working hardware functionality.

---

## 3. Strict Distinctions Enforced Going Forward

1. **Compilation ≠ Functional Execution:**
   A Rust crate compiling cleanly proves type safety and ABI agreement. It does not prove that a peripheral driver functions on silicon.
2. **QEMU Simulation ≠ Moto G60 Hardware Verification:**
   QEMU virt tests a generic Cortex-A76 with PL011 UART and GICv2. It provides zero evidence for Qualcomm SM7150 TLMM GPIO pinmuxing, DSI display panel timings, or Ilitek touch controllers.
3. **No Overwriting Failures:**
   Test runner scripts must write immutable, timestamped error records when runs fail, and must never report success based on prior artifacts.


#!/usr/bin/env python3
"""
Ind OS SP-55 Key Ceremony Tooling Runtime Verification Harness
Target: 2-of-3 Threshold Signing (INV-CEREMONY-001), Compromised Key Revocation (INV-CEREMONY-003),
        Ceremony Syscall Interface (REQ-SEC-108, DEF-003), and Native EL0 Integration.
Standards: Bible §8.13, REQ-SEC-108, DEF-003, INV-CEREMONY-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp55-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_223", "STAGE:223_KEY_CEREMONY_INIT"),
    ("STAGE_224", "STAGE:224_CEREMONY_THRESHOLD_SIGNING_QUORUM"),
    ("STAGE_225", "STAGE:225_CEREMONY_INSUFFICIENT_QUORUM_REJECTION"),
    ("STAGE_226", "STAGE:226_CEREMONY_COMPROMISE_REVOCATION"),
    ("STAGE_227", "STAGE:227_SP55_CEREMONY_READY"),
    ("TEST_1", "[TEST 1/10] Key ceremony engine initialized with 3 custodians (REQ-SEC-108): PASSED"),
    ("TEST_2", "[TEST 2/10] Zero signatures submitted: quorum evaluation returns false (INV-CEREMONY-001): PASSED"),
    ("TEST_3", "[TEST 3/10] Unknown custodian submission rejected: PASSED"),
    ("TEST_4", "[TEST 4/10] Forged signature rejected with InvalidSignature: PASSED"),
    ("TEST_5", "[TEST 5/10] First valid custodian signature accepted: sig count = 1: PASSED"),
    ("TEST_6", "[TEST 6/10] Duplicate custodian signature submission rejected: PASSED"),
    ("TEST_7", "[TEST 7/10] Single signature insufficient for 2-of-3 threshold quorum: PASSED"),
    ("TEST_8", "[TEST 8/10] Second valid custodian signature satisfies 2-of-3 quorum (INV-CEREMONY-001): PASSED"),
    ("TEST_9", "[TEST 9/10] Compromised custodian key revocation and signature rejection (INV-CEREMONY-003): PASSED"),
    ("TEST_10", "[TEST 10/10] Quorum reconstitution with remaining non-compromised active custodians (INV-CEREMONY-003): PASSED"),
    ("PHASE_P_STAGE", "[SP55:STAGE_18_CEREMONY] Executing Key Ceremony Tooling in EL0..."),
    ("WORKER_SPAWNED", "[SP55:CEREMONY_WORKER_SPAWNED] Native ceremony worker spawned as PID 22"),
    ("WORKER_EL0_START", "[CEREMONY_WORKER] Native key ceremony worker running in EL0 (SP-55)"),
    ("WORKER_SUBMIT_SIG", "[CEREMONY_WORKER] Custodian signatures submitted and verified via syscall (REQ-SEC-108)"),
    ("WORKER_QUORUM_VERIFY", "[CEREMONY_WORKER] 2-of-3 threshold signing quorum ratified (INV-CEREMONY-001)"),
    ("WORKER_REVOKE_KEY", "[CEREMONY_WORKER] Compromised custodian key revoked; quorum reconstituted (INV-CEREMONY-003)"),
    ("REAP_WORKER", "[SP55:REAP_CEREMONY_WORKER] Ceremony worker PID 22 cleanly reaped by PID 1 supervisor"),
    ("CEREMONY_VERIFIED", "[SP55:CEREMONY_VERIFIED] SP-55 Key Ceremony Tooling verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp55_ceremony():
    print("==================================================")
    print(" Ind OS SP-55 Key Ceremony Acceptance Verifier   ")
    print(" Target: Threshold Signing, Quorum & EL0         ")
    print("==================================================")

    # 1. Verify Log Existence
    print(f"\n[CHECK 1/5] Checking execution log: {LOG_PATH}...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Log file does not exist: {LOG_PATH}")
        sys.exit(1)
    
    with open(LOG_PATH, "r") as f:
        log_content = f.read()
    print(f"  ✓ Execution log found ({len(log_content)} bytes)")

    # 2. Verify Markers
    print(f"\n[CHECK 2/5] Verifying all {len(REQUIRED_MARKERS)} acceptance markers...")
    passed = 0
    for name, marker in REQUIRED_MARKERS:
        if marker in log_content:
            print(f"  ✓ [{name}] {marker}")
            passed += 1
        else:
            print(f"  ❌ MISSING: [{name}] '{marker}'")

    if passed != len(REQUIRED_MARKERS):
        print(f"\n❌ FAIL: Only {passed}/{len(REQUIRED_MARKERS)} markers verified in {LOG_PATH}")
        sys.exit(1)

    print(f"\n  ✓ All {passed}/{len(REQUIRED_MARKERS)} acceptance markers verified successfully!")

    # 3. Verify Clean Execution
    print("\n[CHECK 3/5] Verifying zero fatal errors or kernel panics...")
    if "[PANIC]" in log_content or "FATAL" in log_content:
        print("❌ FAIL: Kernel panic detected in execution log")
        sys.exit(1)
    print("  ✓ Zero panics or fatal exceptions detected")

    # 4. Check Dual-Granule Configuration
    print("\n[CHECK 4/5] Checking dual-granule MMU and ASID isolation...")
    if "TGran16 (Kernel): Supported" not in log_content or "TGran4 (User):    Supported" not in log_content:
        print("❌ FAIL: Hardware dual-granule configuration missing from log")
        sys.exit(1)
    if "ASID: 22" not in log_content:
        print("❌ FAIL: ASID isolation missing for ceremony_worker PID 22")
        sys.exit(1)
    print("  ✓ Dual-granule (TG1=16KB, TG0=4KB) and ASID 22 isolation verified")

    # 5. Manifest generation
    print("\n[CHECK 5/5] Generating acceptance ratification manifest...")
    manifest_dir = "evidence/SP-55"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "acceptance_manifest.json")
    manifest_data = {
        "sprint": "SP-55",
        "milestone": "Key Ceremony Tooling (REQ-SEC-108, DEF-003)",
        "status": "PASSED & RATIFIED",
        "markers_verified": passed,
        "runtime_log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)
    print(f"  ✓ Manifest written to {manifest_file}")

    print("\n==================================================")
    print("  SP-55 KEY CEREMONY ACCEPTANCE RATIFIED!         ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp55_ceremony()

#!/usr/bin/env python3
"""
Ind OS SP-58 Integration Suite v2 Acceptance Verifier
Target: Update Interruption Resilience (INV-SOAK-NET-001), Packet Storm Fuzzing (INV-SOAK-NET-002),
        Short-Duration Network Soak (INV-SOAK-NET-003), and Native EL0 Integration.
Standards: Bible §8.13, Table 19.2, INV-SOAK-NET-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp58-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_238", "STAGE:238_INTEGRATION_V2_INIT"),
    ("STAGE_239", "STAGE:239_UPDATE_INTERRUPTION_RESILIENCE"),
    ("STAGE_240", "STAGE:240_PACKET_STORM_FUZZING"),
    ("STAGE_241", "STAGE:241_FULL_SYSTEM_NETWORK_SOAK"),
    ("STAGE_242", "STAGE:242_SP58_SOAK_READY"),
    ("TEST_1", "[TEST 1/10] Integration Suite v2 harness initialized with bounded memory tracking: PASSED"),
    ("TEST_2", "[TEST 2/10] Power cut during slot staging preserves active Slot A without corruption (INV-SOAK-NET-001): PASSED"),
    ("TEST_3", "[TEST 3/10] Power cut during atomic slot switch recovers cleanly to active Slot A (INV-SOAK-NET-001): PASSED"),
    ("TEST_4", "[TEST 4/10] Truncated header malformed packet safely dropped without panic (INV-SOAK-NET-002): PASSED"),
    ("TEST_5", "[TEST 5/10] Checksum corrupted packet safely dropped and quarantined (INV-SOAK-NET-002): PASSED"),
    ("TEST_6", "[TEST 6/10] Jumbo oversized packet exceeding MTU safely dropped (INV-SOAK-NET-002): PASSED"),
    ("TEST_7", "[TEST 7/10] Unknown IP protocol frame handled safely without panics (INV-SOAK-NET-002): PASSED"),
    ("TEST_8", "[TEST 8/10] Out-of-order sequence packet handled without state corruption (INV-SOAK-NET-002): PASSED"),
    ("TEST_9", "[TEST 9/10] 100-packet malformed storm injected with 100% rejection and 0 panics (INV-SOAK-NET-002): PASSED"),
    ("TEST_10", "[TEST 10/10] Concurrent multi-cycle network soak executed: zero memory leaks, 100% survival (INV-SOAK-NET-003): PASSED"),
    ("PHASE_S_STAGE", "[SP58:STAGE_21_SOAK] Executing Integration Suite v2 in EL0..."),
    ("WORKER_SPAWNED", "[SP58:SOAK_WORKER_SPAWNED] Native soak worker spawned as PID 25"),
    ("WORKER_EL0_START", "[SOAK_WORKER] Native integration suite soak worker running in EL0 (SP-58)"),
    ("WORKER_POWER_CUT", "[SOAK_WORKER] Update interruption resilience verified via syscall (INV-SOAK-NET-001)"),
    ("WORKER_STORM", "[SOAK_WORKER] Packet storm fuzzing resilience verified via syscall (INV-SOAK-NET-002)"),
    ("WORKER_SOAK", "[SOAK_WORKER] Short-duration network soak verified; zero leaks detected (INV-SOAK-NET-003)"),
    ("REAP_WORKER", "[SP58:REAP_SOAK_WORKER] Soak worker PID 25 cleanly reaped by PID 1 supervisor"),
    ("SOAK_VERIFIED", "[SP58:SOAK_VERIFIED] SP-58 Integration Suite v2 verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp58_soak():
    print("==================================================")
    print(" Ind OS SP-58 Integration Suite Acceptance Verifier")
    print(" Target: Fuzzing, Update Resilience & EL0         ")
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
    if "ASID: 25" not in log_content:
        print("❌ FAIL: ASID isolation missing for soak_worker PID 25")
        sys.exit(1)
    print("  ✓ Dual-granule (TG1=16KB, TG0=4KB) and ASID 25 isolation verified")

    # 5. Manifest generation
    print("\n[CHECK 5/5] Generating acceptance ratification manifest...")
    manifest_dir = "evidence/SP-58"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "acceptance_manifest.json")
    manifest_data = {
        "sprint": "SP-58",
        "milestone": "Integration Suite v2 (Fuzzing, Update Resilience, Soak)",
        "status": "PASSED & RATIFIED",
        "markers_verified": passed,
        "runtime_log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)
    print(f"  ✓ Manifest written to {manifest_file}")

    print("\n==================================================")
    print("  SP-58 INTEGRATION SUITE ACCEPTANCE RATIFIED!    ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp58_soak()

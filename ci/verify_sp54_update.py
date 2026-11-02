#!/usr/bin/env python3
"""
Ind OS SP-54 Update Service Runtime Verification Harness
Target: A/B Partition Topology, Signed Manifests (INV-UPD-002), Atomic Slot Switch (INV-UPD-001),
        Verified Rollback (INV-UPD-003), Policy Controls (INV-UPD-004), and Native EL0 Integration.
Standards: Bible §8.13, REQ-USE-205, INV-UPD-001..004, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp54-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_218", "STAGE:218_UPDATE_SERVICE_INIT"),
    ("STAGE_219", "STAGE:219_UPDATE_SIGNED_MANIFEST_VERIFICATION"),
    ("STAGE_220", "STAGE:220_UPDATE_ATOMIC_SLOT_SWITCH"),
    ("STAGE_221", "STAGE:221_UPDATE_VERIFIED_ROLLBACK"),
    ("STAGE_222", "STAGE:222_SP54_UPDATE_READY"),
    ("TEST_1", "[TEST 1/10] Update manager initializes with active Slot A (REQ-USE-205): PASSED"),
    ("TEST_2", "[TEST 2/10] Manual approval policy rejects staging without explicit consent (INV-UPD-004): PASSED"),
    ("TEST_3", "[TEST 3/10] Manifest with invalid cryptographic signature rejected (INV-UPD-002): PASSED"),
    ("TEST_4", "[TEST 4/10] Manifest with checksum mismatch/tampered bytes rejected (INV-UPD-002): PASSED"),
    ("TEST_5", "[TEST 5/10] Valid signed manifest and verified image payload staged to Slot B: PASSED"),
    ("TEST_6", "[TEST 6/10] Premature atomic switch without staged update rejected: PASSED"),
    ("TEST_7", "[TEST 7/10] Atomic slot switch transitions active slot to Slot B pending verification (INV-UPD-001): PASSED"),
    ("TEST_8", "[TEST 8/10] Simulated boot health check failure triggers automatic rollback to Slot A (INV-UPD-003): PASSED"),
    ("TEST_9", "[TEST 9/10] Power interruption during staging safely resets target slot: PASSED"),
    ("TEST_10", "[TEST 10/10] Successful staging, switch, and health ratification confirms Slot B active: PASSED"),
    ("PHASE_O_STAGE", "[SP54:STAGE_17_UPDATE] Executing Update Service in EL0..."),
    ("WORKER_SPAWNED", "[SP54:UPDATE_WORKER_SPAWNED] Native update worker spawned as PID 21"),
    ("WORKER_EL0_START", "[UPDATE_WORKER] Native update service worker running in EL0 (SP-54)"),
    ("WORKER_SLOT_QUERY", "[UPDATE_WORKER] Active slot queried and A/B partition topology verified (INV-UPD-001)"),
    ("WORKER_STAGE_MANIFEST", "[UPDATE_WORKER] Signed manifest validated and staged with user consent (INV-UPD-002, INV-UPD-004)"),
    ("WORKER_ATOMIC_SWITCH", "[UPDATE_WORKER] Atomic slot switch executed; rollback safeguard active (INV-UPD-001, INV-UPD-003)"),
    ("REAP_WORKER", "[SP54:REAP_UPDATE_WORKER] Update worker PID 21 cleanly reaped by PID 1 supervisor"),
    ("UPDATE_VERIFIED", "[SP54:UPDATE_VERIFIED] SP-54 Update Service verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp54_update():
    print("==================================================")
    print(" Ind OS SP-54 Update Service Acceptance Verifier  ")
    print(" Target: A/B Slots, Manifests, Rollback & EL0    ")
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
    if "ASID: 21" not in log_content:
        print("❌ FAIL: ASID isolation missing for update_worker PID 21")
        sys.exit(1)
    print("  ✓ Dual-granule (TG1=16KB, TG0=4KB) and ASID 21 isolation verified")

    # 5. Manifest generation
    print("\n[CHECK 5/5] Generating acceptance ratification manifest...")
    manifest_dir = "evidence/SP-54"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "acceptance_manifest.json")
    manifest_data = {
        "sprint": "SP-54",
        "milestone": "A/B Update Service (REQ-USE-205)",
        "status": "PASSED & RATIFIED",
        "markers_verified": passed,
        "runtime_log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)
    print(f"  ✓ Manifest written to {manifest_file}")

    print("\n==================================================")
    print("  SP-54 UPDATE SERVICE ACCEPTANCE RATIFIED!       ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp54_update()

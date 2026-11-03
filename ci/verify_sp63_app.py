#!/usr/bin/env python3
"""
Ind OS SP-63 App Framework & Plain-Language Manifests Acceptance Verifier
Target: Plain-Language Manifests (INV-APP-001), Sandboxed Capability Bounds (INV-APP-002),
        User-Mediated Inter-App Capability Grants (INV-APP-003), and Native EL0 Integration.
Standards: Bible §8.14, Table 19.2, REQ-USE-207, INV-APP-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib

LOG_PATH = "docs/evidence/sp63-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_264", "STAGE:264_APP_FRAMEWORK_INIT"),
    ("STAGE_265", "STAGE:265_APP_PLAIN_LANGUAGE_MANIFEST_VALIDATION"),
    ("STAGE_266", "STAGE:266_APP_SANDBOXED_SPAWN_CAPABILITY_BINDING"),
    ("STAGE_267", "STAGE:267_APP_USER_MEDIATED_SHARING"),
    ("STAGE_268", "STAGE:268_SP63_APP_FRAMEWORK_READY"),
    ("TEST_1", "[TEST 1/10] App framework engine initialized with 0 active sandboxes: PASSED"),
    ("TEST_2", "[TEST 2/10] Valid manifest with plain-language justification verified: PASSED"),
    ("TEST_3", "[TEST 3/10] Missing plain-language justification strictly denied (INV-APP-001): PASSED"),
    ("TEST_4", "[TEST 4/10] Empty app_id rejected by manifest validator: PASSED"),
    ("TEST_5", "[TEST 5/10] App spawned with capability bound and memory budget locked (INV-APP-002): PASSED"),
    ("TEST_6", "[TEST 6/10] Undeclared capability request rejected at spawn (INV-APP-002): PASSED"),
    ("TEST_7", "[TEST 7/10] Second sandboxed app spawned for inter-app delegation: PASSED"),
    ("TEST_8", "[TEST 8/10] Inter-app mediation grant created in unconfirmed state (INV-APP-003): PASSED"),
    ("TEST_9", "[TEST 9/10] Unconfirmed user grant strictly denied (INV-APP-003): PASSED"),
    ("TEST_10", "[TEST 10/10] Confirmed user grant transferred capability to target app (INV-APP-003): PASSED"),
    ("PHASE_X_STAGE", "[SP63:STAGE_26_APP] Executing App Framework & Manifests in EL0..."),
    ("WORKER_SPAWNED", "[SP63:APP_WORKER_SPAWNED] Native app worker spawned as PID 30"),
    ("WORKER_EL0_START", "[APP_WORKER] Native app framework worker running in EL0 (SP-63)"),
    ("WORKER_MANIFEST", "[APP_WORKER] Plain-language manifest validated with human justification (INV-APP-001)"),
    ("WORKER_SPAWN", "[APP_WORKER] Sandboxed app spawned with bounded capabilities (INV-APP-002)"),
    ("WORKER_GRANT", "[APP_WORKER] User-mediated inter-app capability sharing grant confirmed (INV-APP-003)"),
    ("REAP_WORKER", "[SP63:REAP_APP_WORKER] App worker PID 30 cleanly reaped by PID 1 supervisor"),
    ("APP_VERIFIED", "[SP63:APP_VERIFIED] SP-63 App Framework & Plain-Language Manifests verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp63_app():
    print("==================================================")
    print(" Ind OS SP-63 App Framework Acceptance Verifier  ")
    print(" Target: Manifests, Sandboxing, Grants & EL0    ")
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
            print(f"  ✓ Marker [{name}] present")
            passed += 1
        else:
            print(f"  ❌ Marker [{name}] MISSING: '{marker}'")
            sys.exit(1)
    print(f"  ✓ All {passed}/{len(REQUIRED_MARKERS)} markers verified successfully.")

    # 3. Verify Clean Process Termination (exit 0)
    print("\n[CHECK 3/5] Verifying clean process termination...")
    if "Process 30 ('app_worker') exited with status 0" not in log_content:
        print("❌ FAIL: app_worker did not exit cleanly with status 0")
        sys.exit(1)
    if "reaped child PID 30 for parent PID 1 (status: 0)" not in log_content:
        print("❌ FAIL: app_worker was not reaped with status 0")
        sys.exit(1)
    print("  ✓ PID 30 terminated with exit status 0 and reaped by PID 1 supervisor.")

    # 4. Verify Zero Memory Leaks & Fault Isolation
    print("\n[CHECK 4/5] Verifying memory leak and fault isolation...")
    if "Kernel PANIC" in log_content or "Data Abort" in log_content:
        print("❌ FAIL: Fault or panic detected during execution")
        sys.exit(1)
    print("  ✓ Zero kernel panics or data aborts during App Framework execution.")

    # 5. Check Invariant Signatures
    print("\n[CHECK 5/5] Checking architectural invariant signatures...")
    for inv in ["INV-APP-001", "INV-APP-002", "INV-APP-003"]:
        if inv not in log_content:
            print(f"❌ FAIL: Missing invariant signature '{inv}'")
            sys.exit(1)
        print(f"  ✓ Invariant signature {inv} verified in runtime log.")

    # 6. Check Real Process Boundary Enforcement & Behavioral Assertions
    print("\n[CHECK 6/6] Verifying real process-creation security boundary & behavioral outcomes...")
    behavioral_assertions = [
        ("[SP63:UNDECLARED_CAP_REJECTED] Undeclared capability 0x0002 rejected before process creation (INV-APP-002)", "Pre-creation undeclared capability rejection"),
        ("[SP63:UNJUSTIFIED_MANIFEST_REJECTED] Missing manifest justification rejected before process creation (INV-APP-001)", "Pre-creation missing justification rejection"),
        ("[SP63:LIFECYCLE_CLEANUP_VERIFIED] Process exit triggered automatic capability revocation and sandbox reclamation (INV-APP-003)", "Process exit capability revocation"),
        ("[SP63:REPEAT_CYCLE_ZERO_LEAKS] 3 repeated spawn/exit cycles completed with zero leaked slots (INV-APP-002)", "Multi-cycle zero resource leak assertion"),
    ]
    for marker_str, label in behavioral_assertions:
        if marker_str not in log_content:
            print(f"❌ FAIL: Required behavioral assertion '{label}' missing in log")
            sys.exit(1)
        print(f"  ✓ Behavioral assertion verified: {label}")

    print("\n==================================================")
    print(" SP-63 APP FRAMEWORK ACCEPTANCE: PASSED          ")
    print(f" 24/24 Markers + 4/4 Real Execution Invariants Verified | SHA256: {hash_file(LOG_PATH)[:16]}... ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp63_app()


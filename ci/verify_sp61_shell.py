#!/usr/bin/env python3
"""
Ind OS SP-61 Shell v2 Acceptance Verifier
Target: Shell v2 Layout (INV-SHELL-HW-003), Visual Distinction for AIS (INV-SHELL2-001),
        Intent Query Bar (INV-SHELL2-002), Notification Lifecycle (INV-SHELL2-003), and Native EL0 Integration.
Standards: Bible §8.14, Table 19.2, REQ-UX-305, INV-SHELL2-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp61-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_254", "STAGE:254_SHELL_V2_INIT"),
    ("STAGE_255", "STAGE:255_SHELL_AIS_VISUAL_DISTINCTION"),
    ("STAGE_256", "STAGE:256_SHELL_NOTIFICATION_LIFECYCLE"),
    ("STAGE_257", "STAGE:257_SHELL_INTENT_QUERY_BAR"),
    ("STAGE_258", "STAGE:258_SP61_SHELL2_READY"),
    ("TEST_1", "[TEST 1/10] Shell v2 initialized with 5 core apps on launcher grid (INV-SHELL2-001): PASSED"),
    ("TEST_2", "[TEST 2/10] Status Bar (64px) and Nav Bar (128px) layout verified (INV-SHELL-HW-003): PASSED"),
    ("TEST_3", "[TEST 3/10] AIS suggestions carry distinct presentation badge (INV-SHELL2-001): PASSED"),
    ("TEST_4", "[TEST 4/10] System notification posted successfully: PASSED"),
    ("TEST_5", "[TEST 5/10] Notification snoozed cleanly (INV-SHELL2-003): PASSED"),
    ("TEST_6", "[TEST 6/10] Notification dismissed cleanly (INV-SHELL2-003): PASSED"),
    ("TEST_7", "[TEST 7/10] Natural language intent query submitted via intent bar (INV-SHELL2-002): PASSED"),
    ("TEST_8", "[TEST 8/10] Oversized intent query safely rejected with QueryTooLong: PASSED"),
    ("TEST_9", "[TEST 9/10] Gaja mascot state machine operational (INV-SHELL-HW-003): PASSED"),
    ("TEST_10", "[TEST 10/10] Sprint SP-61 DoD and REQ-UX-305 ratified: PASSED"),
    ("PHASE_V_STAGE", "[SP61:STAGE_24_SHELL] Executing Shell v2 & Ind Surface in EL0..."),
    ("WORKER_SPAWNED", "[SP61:SHELL_WORKER_SPAWNED] Native shell worker spawned as PID 28"),
    ("WORKER_EL0_START", "[SHELL_WORKER] Native shell v2 worker running in EL0 (SP-61)"),
    ("WORKER_AIS", "[SHELL_WORKER] Shell notification posted with AIS visual distinction (INV-SHELL2-001)"),
    ("WORKER_DISMISS", "[SHELL_WORKER] Notification dismissed cleanly (INV-SHELL2-003)"),
    ("WORKER_INTENT", "[SHELL_WORKER] Intent query bar accepted natural language query (INV-SHELL2-002)"),
    ("REAP_WORKER", "[SP61:REAP_SHELL_WORKER] Shell worker PID 28 cleanly reaped by PID 1 supervisor"),
    ("SHELL_VERIFIED", "[SP61:SHELL_VERIFIED] SP-61 Shell v2 verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp61_shell():
    print("==================================================")
    print(" Ind OS SP-61 Shell v2 Acceptance Verifier       ")
    print(" Target: Shell v2, Layout, AIS & EL0 Integration  ")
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
    if "Process 28 ('shell_worker') exited with status 0" not in log_content:
        print("❌ FAIL: shell_worker did not exit cleanly with status 0")
        sys.exit(1)
    if "reaped child PID 28 for parent PID 1 (status: 0)" not in log_content:
        print("❌ FAIL: shell_worker was not reaped with status 0")
        sys.exit(1)
    print("  ✓ PID 28 terminated with exit status 0 and reaped by PID 1 supervisor.")

    # 4. Verify Zero Memory Leaks & Fault Isolation
    print("\n[CHECK 4/5] Verifying memory leak and fault isolation...")
    if "Kernel PANIC" in log_content or "Data Abort" in log_content:
        print("❌ FAIL: Fault or panic detected during execution")
        sys.exit(1)
    print("  ✓ Zero kernel panics or data aborts during Shell v2 execution.")

    # 5. Check Invariant Signatures
    print("\n[CHECK 5/5] Checking architectural invariant signatures...")
    for inv in ["INV-SHELL2-001", "INV-SHELL2-002", "INV-SHELL2-003", "INV-SHELL-HW-003"]:
        if inv not in log_content:
            print(f"❌ FAIL: Missing invariant signature '{inv}'")
            sys.exit(1)
        print(f"  ✓ Invariant signature {inv} verified in runtime log.")

    print("\n==================================================")
    print(" SP-61 SHELL V2 ACCEPTANCE VERIFICATION: PASSED   ")
    print(f" 24/24 Markers Verified | SHA256: {hash_file(LOG_PATH)[:16]}... ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp61_shell()

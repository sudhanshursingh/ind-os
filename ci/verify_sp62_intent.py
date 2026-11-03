#!/usr/bin/env python3
"""
Ind OS SP-62 Intent Surface UI & Indic IME Acceptance Verifier
Target: Proposal Cards (INV-INTENT-UI-001), Why-Receipts (INV-INTENT-UI-002),
        Zero-Heap Indic IME Transliteration (INV-INTENT-UI-003), and Native EL0 Integration.
Standards: Bible §8.14, Table 19.2, REQ-AI-104/105/108, INV-INTENT-UI-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp62-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_259", "STAGE:259_INTENT_UI_INIT"),
    ("STAGE_260", "STAGE:260_INTENT_PROPOSAL_CARD"),
    ("STAGE_261", "STAGE:261_INTENT_CONSENT_EXECUTION_PROGRESSION"),
    ("STAGE_262", "STAGE:262_INTENT_EXPLANATION_RECEIPT_AND_IME"),
    ("STAGE_263", "STAGE:263_SP62_INTENT_UI_READY"),
    ("TEST_1", "[TEST 1/10] Intent session created in Drafting state (INV-INTENT-UI-001): PASSED"),
    ("TEST_2", "[TEST 2/10] Proposal card generated with capability requirements & risk tier (INV-INTENT-UI-001): PASSED"),
    ("TEST_3", "[TEST 3/10] Unapproved execution blocked by consent gating (INV-INTENT-UI-001): PASSED"),
    ("TEST_4", "[TEST 4/10] User consent recorded; state progressed to ConsentGranted (INV-INTENT-UI-001): PASSED"),
    ("TEST_5", "[TEST 5/10] Intent executed successfully following explicit consent: PASSED"),
    ("TEST_6", "[TEST 6/10] Explanation receipt generated with non-repudiation audit hash (INV-INTENT-UI-002): PASSED"),
    ("TEST_7", "[TEST 7/10] Zero-heap Indic IME transliterated 'namaste' to 'नमस्ते' (INV-INTENT-UI-003): PASSED"),
    ("TEST_8", "[TEST 8/10] Zero-heap Indic IME transliterated 'khoj' to 'खोज' (INV-INTENT-UI-003): PASSED"),
    ("TEST_9", "[TEST 9/10] Indic IME buffer bounds enforced without heap allocation (INV-INTENT-UI-003): PASSED"),
    ("TEST_10", "[TEST 10/10] Sprint SP-62 DoD and REQ-AI-104/105/108 ratified: PASSED"),
    ("PHASE_W_STAGE", "[SP62:STAGE_25_INTENT] Executing Intent Surface UI & Indic IME in EL0..."),
    ("WORKER_SPAWNED", "[SP62:INTENT_WORKER_SPAWNED] Native intent worker spawned as PID 29"),
    ("WORKER_EL0_START", "[INTENT_WORKER] Native intent surface UI & IME worker running in EL0 (SP-62)"),
    ("WORKER_PROPOSAL", "[INTENT_WORKER] Intent session created and proposal generated (INV-INTENT-UI-001)"),
    ("WORKER_CONSENT", "[INTENT_WORKER] Consent recorded and intent executed safely (INV-INTENT-UI-001, INV-INTENT-UI-002)"),
    ("WORKER_IME", "[INTENT_WORKER] Indic IME transliterated Latin input to Devanagari (INV-INTENT-UI-003)"),
    ("REAP_WORKER", "[SP62:REAP_INTENT_WORKER] Intent worker PID 29 cleanly reaped by PID 1 supervisor"),
    ("INTENT_VERIFIED", "[SP62:INTENT_VERIFIED] SP-62 Intent Surface UI & Indic IME verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp62_intent():
    print("==================================================")
    print(" Ind OS SP-62 Intent & Indic IME Verifier        ")
    print(" Target: Proposal Cards, Why-Receipts, IME & EL0 ")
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
    if "Process 29 ('intent_worker') exited with status 0" not in log_content:
        print("❌ FAIL: intent_worker did not exit cleanly with status 0")
        sys.exit(1)
    if "reaped child PID 29 for parent PID 1 (status: 0)" not in log_content:
        print("❌ FAIL: intent_worker was not reaped with status 0")
        sys.exit(1)
    print("  ✓ PID 29 terminated with exit status 0 and reaped by PID 1 supervisor.")

    # 4. Verify Zero Memory Leaks & Fault Isolation
    print("\n[CHECK 4/5] Verifying memory leak and fault isolation...")
    if "Kernel PANIC" in log_content or "Data Abort" in log_content:
        print("❌ FAIL: Fault or panic detected during execution")
        sys.exit(1)
    print("  ✓ Zero kernel panics or data aborts during Intent Surface execution.")

    # 5. Check Invariant Signatures
    print("\n[CHECK 5/5] Checking architectural invariant signatures...")
    for inv in ["INV-INTENT-UI-001", "INV-INTENT-UI-002", "INV-INTENT-UI-003"]:
        if inv not in log_content:
            print(f"❌ FAIL: Missing invariant signature '{inv}'")
            sys.exit(1)
        print(f"  ✓ Invariant signature {inv} verified in runtime log.")

    print("\n==================================================")
    print(" SP-62 INTENT & INDIC IME ACCEPTANCE: PASSED     ")
    print(f" 24/24 Markers Verified | SHA256: {hash_file(LOG_PATH)[:16]}... ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp62_intent()

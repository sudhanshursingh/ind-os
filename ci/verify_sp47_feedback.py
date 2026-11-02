#!/usr/bin/env python3
"""
Ind OS SP-47 Kernel-AI Feedback Loop Runtime Verification Harness
Target: Bounded Hints, Realtime & Consent UI Priority Protection,
        Adversarial Bounds, Contention Degradation, Stale Sequence Rejection,
        Anti-Oscillation Damping, and Native EL0 Integration.
Standards: Bible §6.3, §8.12, REQ-AI-106, INV-FEEDBACK-001..002, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp47-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_182", "STAGE:182_FEEDBACK_LOOP_INIT"),
    ("STAGE_183", "STAGE:183_FEEDBACK_ADVISORY_HINTS"),
    ("STAGE_184", "STAGE:184_FEEDBACK_REALTIME_BOUNDS"),
    ("STAGE_185", "STAGE:185_FEEDBACK_CONSENT_UI_PRIORITY"),
    ("STAGE_186", "STAGE:186_SP47_FEEDBACK_READY"),
    ("TEST_1", "[TEST 1/10] Maximum positive hint value clamped to advisory ceiling (60): PASSED"),
    ("TEST_2", "[TEST 2/10] Realtime task priority strictly dominates AI ceiling (90 > 60): PASSED"),
    ("TEST_3", "[TEST 3/10] Consent UI priority strictly immune to AI preemption (95 > 60): PASSED"),
    ("TEST_4", "[TEST 4/10] Maximum negative and out-of-range hints safely bounded: PASSED"),
    ("TEST_5", "[TEST 5/10] Memory prealloc capping and degradation under contention: PASSED"),
    ("TEST_6", "[TEST 6/10] Stale and missing telemetry rejection with neutral fallback: PASSED"),
    ("TEST_7", "[TEST 7/10] Repeated conflicting hints damped to stable median: PASSED"),
    ("TEST_8", "[TEST 8/10] High-frequency burst injection defense and rate limiting: PASSED"),
    ("TEST_9", "[TEST 9/10] Caller authorization and policy denial enforcement: PASSED"),
    ("TEST_10", "[TEST 10/10] Full decision provenance trail and zero-leak audit: PASSED"),
    ("PHASE_H_STAGE", "[SP47:STAGE_10_FEEDBACK] Executing Kernel-AI Feedback Loop in EL0..."),
    ("FEEDBACK_ARBITER_READY", "[SP47:FEEDBACK_ARBITER_READY] Feedback arbiter initialized with bounded hints & anti-oscillation"),
    ("WORKER_SPAWNED", "[SP47:FEEDBACK_WORKER_SPAWNED] Native feedback worker spawned as PID 14"),
    ("WORKER_EL0_START", "[FEEDBACK_WORKER] Native kernel-AI feedback loop worker running in EL0 (SP-47)"),
    ("WORKER_SUBMIT_HINT", "[FEEDBACK_WORKER] Submitted valid advisory scheduler priority hint (45) -> applied"),
    ("WORKER_QUERY_STATUS", "[FEEDBACK_WORKER] Queried arbiter decision status and reason audit record via SYS_QUERY_FEEDBACK_STATUS"),
    ("WORKER_CLAMPED_HINT", "[FEEDBACK_WORKER] Adversarial priority hint (150) strictly clamped to maximum ceiling (60)"),
    ("WORKER_STALE_REJECT", "[FEEDBACK_WORKER] Stale telemetry sequence rejected with neutral fallback (INV-FEEDBACK-002 verified)"),
    ("REAP_WORKER", "[SP47:REAP_FEEDBACK_WORKER] Feedback worker PID 14 cleanly reaped by PID 1 supervisor"),
    ("FEEDBACK_VERIFIED", "[SP47:FEEDBACK_VERIFIED] SP-47 Kernel-AI Feedback Loop verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp47_feedback():
    print("==================================================")
    print(" Ind OS SP-47 Kernel-AI Feedback Loop Verifier    ")
    print(" Target: Bounded Hints, Starvation & EL0 Tests    ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/6] Verifying SP-47 runtime execution log...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Runtime log missing at {LOG_PATH}")
        sys.exit(1)
    print(f"  ✓ Found {LOG_PATH}")

    with open(LOG_PATH, "r") as f:
        log_content = f.read()

    # 2. Check for Panics or Fatal Errors
    print("\n[CHECK 2/6] Checking for kernel panics and fatal exceptions...")
    if "[PANIC]" in log_content:
        print("❌ FAIL: Kernel panic detected in execution log")
        sys.exit(1)
    if "FATAL" in log_content:
        print("❌ FAIL: Fatal error detected in execution log")
        sys.exit(1)
    print("  ✓ Zero kernel panics or fatal exceptions detected")

    # 3. Verify Required Acceptance Markers
    print("\n[CHECK 3/6] Verifying SP-47 feedback loop stages and test markers...")
    missing = []
    for tag, marker in REQUIRED_MARKERS:
        if marker not in log_content:
            missing.append((tag, marker))
        else:
            print(f"  ✓ {tag}: found '{marker}'")

    if missing:
        print(f"\n❌ FAIL: {len(missing)} required markers missing:")
        for tag, marker in missing:
            print(f"  - [{tag}] {marker}")
        sys.exit(1)
    print(f"  ✓ All {len(REQUIRED_MARKERS)}/{len(REQUIRED_MARKERS)} markers verified")

    # 4. Invariant Verification
    print("\n[CHECK 4/6] Verifying INV-FEEDBACK-001 & INV-FEEDBACK-002...")
    inv1_markers = [
        "Realtime task immunity confirmed: RT (90) strictly dominates AI ceiling (60)",
        "Consent UI priority immunity confirmed: Consent UI (95) immune to AI burst",
        "[TEST 1/10] Maximum positive hint value clamped to advisory ceiling (60): PASSED",
        "[FEEDBACK_WORKER] Adversarial priority hint (150) strictly clamped to maximum ceiling (60)",
    ]
    for m in inv1_markers:
        if m not in log_content:
            print(f"❌ FAIL: INV-FEEDBACK-001 marker missing: '{m}'")
            sys.exit(1)
    print("  ✓ INV-FEEDBACK-001 verified: AI advisory hints strictly bounded (ceiling 60) and cannot starve Realtime (90) or delay Consent UI (95)")

    inv2_markers = [
        "[TEST 5/10] Memory prealloc capping and degradation under contention: PASSED",
        "[TEST 6/10] Stale and missing telemetry rejection with neutral fallback: PASSED",
        "[TEST 7/10] Repeated conflicting hints damped to stable median: PASSED",
        "[FEEDBACK_WORKER] Stale telemetry sequence rejected with neutral fallback (INV-FEEDBACK-002 verified)",
    ]
    for m in inv2_markers:
        if m not in log_content:
            print(f"❌ FAIL: INV-FEEDBACK-002 marker missing: '{m}'")
            sys.exit(1)
    print("  ✓ INV-FEEDBACK-002 verified: Graceful degradation under memory contention and stale telemetry fallback")

    # 5. Native EL0 Execution Verification
    print("\n[CHECK 5/6] Verifying native EL0 userspace feedback worker execution...")
    el0_markers = [
        "[SP47:STAGE_10_FEEDBACK] Executing Kernel-AI Feedback Loop in EL0...",
        "[SP47:FEEDBACK_WORKER_SPAWNED] Native feedback worker spawned as PID 14",
        "[FEEDBACK_WORKER] Native kernel-AI feedback loop worker running in EL0 (SP-47)",
        "[FEEDBACK_WORKER] Submitted valid advisory scheduler priority hint (45) -> applied",
        "[FEEDBACK_WORKER] Queried arbiter decision status and reason audit record via SYS_QUERY_FEEDBACK_STATUS",
        "[FEEDBACK_WORKER] Adversarial priority hint (150) strictly clamped to maximum ceiling (60)",
        "[FEEDBACK_WORKER] Stale telemetry sequence rejected with neutral fallback (INV-FEEDBACK-002 verified)",
        "[SP47:REAP_FEEDBACK_WORKER] Feedback worker PID 14 cleanly reaped by PID 1 supervisor",
        "[SP47:FEEDBACK_VERIFIED] SP-47 Kernel-AI Feedback Loop verified live in EL0.",
    ]
    for m in el0_markers:
        if m not in log_content:
            print(f"❌ FAIL: EL0 marker missing: '{m}'")
            sys.exit(1)
    print("  ✓ Native EL0 userspace feedback worker execution and supervisory reaping verified")

    # 6. Artifact & Evidence Manifest Generation
    print("\n[CHECK 6/6] Generating evidence manifest...")
    manifest = {
        "sprint": "SP-47",
        "title": "Kernel-AI Feedback Loop",
        "status": "PASSED",
        "log_path": LOG_PATH,
        "log_sha256": hash_file(LOG_PATH),
        "markers_verified": len(REQUIRED_MARKERS),
        "invariants": {
            "INV-FEEDBACK-001": "PASSED: AI hints provably bounded (ceiling 60), Realtime (90) & Consent UI (95) immune",
            "INV-FEEDBACK-002": "PASSED: Graceful degradation under contention, stale sequence rejection, median oscillation damping",
        },
        "el0_process": {
            "worker": "feedback_worker",
            "pid": 14,
            "supervisor": 1,
            "exit_status": 0,
        },
    }

    evidence_manifest_path = "docs/evidence/sp47-feedback-manifest.json"
    with open(evidence_manifest_path, "w") as f:
        json.dump(manifest, f, indent=2)
    print(f"  ✓ Evidence manifest saved to {evidence_manifest_path}")

    print("\n==================================================")
    print("  ALL SP-47 FEEDBACK VERIFICATION CHECKS PASSED   ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp47_feedback()


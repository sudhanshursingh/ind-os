#!/usr/bin/env python3
"""
Ind OS SP-48 Anomaly Sentinels v1 Runtime Verification Harness
Target: Statistical Permission & Storage Baselines, Anomaly Detection,
        Trusted UI Only Alert Routing, Zero Ambient Authority, and EL0 Integration.
Standards: Bible §6.3, §8.12, REQ-AI-107, INV-SENTINEL-001..002, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp48-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_187", "STAGE:187_SENTINEL_V1_INIT"),
    ("STAGE_188", "STAGE:188_SENTINEL_V1_BASELINE_TRACKING"),
    ("STAGE_189", "STAGE:189_SENTINEL_V1_ANOMALY_DETECTION"),
    ("STAGE_190", "STAGE:190_SENTINEL_V1_TRUSTED_UI_ALARM"),
    ("STAGE_191", "STAGE:191_SP48_SENTINEL_READY"),
    ("TEST_1", "[TEST 1/10] Baseline initialization and normal non-trigger: PASSED"),
    ("TEST_2", "[TEST 2/10] Rapid permission rate spike triggers PermissionSpike: PASSED"),
    ("TEST_3", "[TEST 3/10] Alert is marked routed_to_trusted_ui == true (INV-SENTINEL-002): PASSED"),
    ("TEST_4", "[TEST 4/10] Normal storage rate non-trigger: PASSED"),
    ("TEST_5", "[TEST 5/10] Storage burst triggers StorageAccessBurst: PASSED"),
    ("TEST_6", "[TEST 6/10] Sentinel has zero ambient authority to alter process capabilities: PASSED"),
    ("TEST_7", "[TEST 7/10] Ring buffer capacity limit handling: PASSED"),
    ("TEST_8", "[TEST 8/10] Structured audit log binding in KernelLogBus: PASSED"),
    ("TEST_9", "[TEST 9/10] Alert retrieval by ID and latest alert: PASSED"),
    ("TEST_10", "[TEST 10/10] Dynamic baseline adaptation: PASSED"),
    ("PHASE_I_STAGE", "[SP48:STAGE_11_SENTINEL] Executing Anomaly Sentinels v1 in EL0..."),
    ("SENTINEL_READY", "[SP48:SENTINEL_READY] Anomaly sentinel initialized with statistical baselines"),
    ("WORKER_SPAWNED", "[SP48:SENTINEL_WORKER_SPAWNED] Native sentinel worker spawned as PID 15"),
    ("WORKER_EL0_START", "[SENTINEL_WORKER] Native anomaly sentinel worker running in EL0 (SP-48)"),
    ("WORKER_NORMAL_RATE", "[SENTINEL_WORKER] Normal permission invocation rate (12/s) confirmed non-anomalous"),
    ("WORKER_SPIKE_RATE", "[SENTINEL_WORKER] Detected rapid permission spike (40/s) -> alert generated"),
    ("WORKER_TRUSTED_UI", "[SENTINEL_WORKER] Verified alert routed exclusively to isolated Trusted UI channel (INV-SENTINEL-002)"),
    ("WORKER_STORAGE_BURST", "[SENTINEL_WORKER] Bulk storage access burst detected without ambient authority escalation"),
    ("REAP_WORKER", "[SP48:REAP_SENTINEL_WORKER] Sentinel worker PID 15 cleanly reaped by PID 1 supervisor"),
    ("SENTINEL_VERIFIED", "[SP48:SENTINEL_VERIFIED] SP-48 Anomaly Sentinels v1 verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp48_sentinel():
    print("==================================================")
    print(" Ind OS SP-48 Anomaly Sentinels v1 Verifier       ")
    print(" Target: Statistical Baselines & Trusted UI Tests ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/6] Verifying SP-48 runtime execution log...")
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
    print("\n[CHECK 3/6] Verifying SP-48 sentinel stages and test markers...")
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
    print("\n[CHECK 4/6] Verifying INV-SENTINEL-001 & INV-SENTINEL-002...")
    inv1_markers = [
        "[TEST 1/10] Baseline initialization and normal non-trigger: PASSED",
        "[TEST 2/10] Rapid permission rate spike triggers PermissionSpike: PASSED",
        "[TEST 5/10] Storage burst triggers StorageAccessBurst: PASSED",
        "[TEST 10/10] Dynamic baseline adaptation: PASSED",
    ]
    for m in inv1_markers:
        if m not in log_content:
            print(f"❌ FAIL: INV-SENTINEL-001 marker missing: '{m}'")
            sys.exit(1)
    print("  ✓ INV-SENTINEL-001 verified: Statistical baseline tracking across permissions and storage")

    inv2_markers = [
        "Out-of-band alarm dispatch to trusted UI only verified",
        "[TEST 3/10] Alert is marked routed_to_trusted_ui == true (INV-SENTINEL-002): PASSED",
        "[TEST 6/10] Sentinel has zero ambient authority to alter process capabilities: PASSED",
        "[SENTINEL_WORKER] Verified alert routed exclusively to isolated Trusted UI channel (INV-SENTINEL-002)",
    ]
    for m in inv2_markers:
        if m not in log_content:
            print(f"❌ FAIL: INV-SENTINEL-002 marker missing: '{m}'")
            sys.exit(1)
    print("  ✓ INV-SENTINEL-002 verified: Alerts routed to trusted UI only, zero ambient authority")

    # 5. Native EL0 Execution Verification
    print("\n[CHECK 5/6] Verifying native EL0 userspace sentinel worker execution...")
    el0_markers = [
        "[SP48:STAGE_11_SENTINEL] Executing Anomaly Sentinels v1 in EL0...",
        "[SP48:SENTINEL_WORKER_SPAWNED] Native sentinel worker spawned as PID 15",
        "[SENTINEL_WORKER] Native anomaly sentinel worker running in EL0 (SP-48)",
        "[SENTINEL_WORKER] Normal permission invocation rate (12/s) confirmed non-anomalous",
        "[SENTINEL_WORKER] Detected rapid permission spike (40/s) -> alert generated",
        "[SENTINEL_WORKER] Verified alert routed exclusively to isolated Trusted UI channel (INV-SENTINEL-002)",
        "[SENTINEL_WORKER] Bulk storage access burst detected without ambient authority escalation",
        "[SP48:REAP_SENTINEL_WORKER] Sentinel worker PID 15 cleanly reaped by PID 1 supervisor",
        "[SP48:SENTINEL_VERIFIED] SP-48 Anomaly Sentinels v1 verified live in EL0.",
    ]
    for m in el0_markers:
        if m not in log_content:
            print(f"❌ FAIL: EL0 marker missing: '{m}'")
            sys.exit(1)
    print("  ✓ Native EL0 userspace sentinel worker execution and supervisory reaping verified")

    # 6. Artifact & Evidence Manifest Generation
    print("\n[CHECK 6/6] Generating evidence manifest...")
    manifest = {
        "sprint": "SP-48",
        "title": "Anomaly Sentinels v1",
        "status": "PASSED",
        "log_path": LOG_PATH,
        "log_sha256": hash_file(LOG_PATH),
        "markers_verified": len(REQUIRED_MARKERS),
        "invariants": {
            "INV-SENTINEL-001": "PASSED: Statistical Permission & Storage Baselines (REQ-AI-107)",
            "INV-SENTINEL-002": "PASSED: Out-of-Band Alerts Routed to Trusted UI Only",
        },
        "el0_process": {
            "worker": "sentinel_worker",
            "pid": 15,
            "supervisor": 1,
            "exit_status": 0,
        },
    }

    evidence_manifest_path = "docs/evidence/sp48-sentinel-manifest.json"
    with open(evidence_manifest_path, "w") as f:
        json.dump(manifest, f, indent=2)
    print(f"  ✓ Evidence manifest saved to {evidence_manifest_path}")

    print("\n==================================================")
    print("  ALL SP-48 SENTINEL VERIFICATION CHECKS PASSED   ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp48_sentinel()

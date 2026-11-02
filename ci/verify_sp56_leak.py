#!/usr/bin/env python3
"""
Ind OS SP-56 Network Leak Sentinel Runtime Verification Harness
Target: Outbound Flow Classification (INV-LEAK-001), Out-of-Band UI Alerting (INV-LEAK-002),
        Quarantine Enforcement (INV-LEAK-003), Volume Burst Monitoring (INV-LEAK-004),
        REQ-AI-107 (network half), and Native EL0 Integration.
Standards: Bible §6.3, §8.13, REQ-AI-107, INV-LEAK-001..004, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp56-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_228", "STAGE:228_LEAK_SENTINEL_INIT"),
    ("STAGE_229", "STAGE:229_LEAK_UNCONSENTED_EGRESS_DETECTION"),
    ("STAGE_230", "STAGE:230_LEAK_VOLUME_BURST_DETECTION"),
    ("STAGE_231", "STAGE:231_LEAK_QUARANTINE_ENFORCEMENT"),
    ("STAGE_232", "STAGE:232_SP56_LEAK_SENTINEL_READY"),
    ("TEST_1", "[TEST 1/10] Network leak sentinel initialized with 1024-byte baseline (REQ-AI-107): PASSED"),
    ("TEST_2", "[TEST 2/10] System-critical egress flow classified as SystemCritical and permitted: PASSED"),
    ("TEST_3", "[TEST 3/10] Consented egress flow within baseline classified as Consented and permitted: PASSED"),
    ("TEST_4", "[TEST 4/10] Unconsented egress flow detected and held for consent (INV-LEAK-001): PASSED"),
    ("TEST_5", "[TEST 5/10] Sentinel alert generated and routed to trusted UI (INV-LEAK-002): PASSED"),
    ("TEST_6", "[TEST 6/10] Zero silent ambient leakage policy enforced (INV-LEAK-003): PASSED"),
    ("TEST_7", "[TEST 7/10] Consented volume burst (>3x baseline) triggers alert with AlertOnly action (INV-LEAK-004): PASSED"),
    ("TEST_8", "[TEST 8/10] Destination IP added to quarantine upon unconsented flow: PASSED"),
    ("TEST_9", "[TEST 9/10] Subsequent flow to quarantined destination blocked with Quarantine action: PASSED"),
    ("TEST_10", "[TEST 10/10] Legitimate flow to non-quarantined destination continues unimpeded: PASSED"),
    ("PHASE_Q_STAGE", "[SP56:STAGE_19_LEAK] Executing Network Leak Sentinel in EL0..."),
    ("WORKER_SPAWNED", "[SP56:LEAK_WORKER_SPAWNED] Native leak sentinel worker spawned as PID 23"),
    ("WORKER_EL0_START", "[LEAK_WORKER] Native network leak sentinel worker running in EL0 (SP-56)"),
    ("WORKER_INSPECT_FLOW", "[LEAK_WORKER] Outbound network flow inspected; unconsented egress held (INV-LEAK-001)"),
    ("WORKER_UI_ALERT", "[LEAK_WORKER] Out-of-band sentinel alert routed to trusted UI (INV-LEAK-002)"),
    ("WORKER_QUARANTINE", "[LEAK_WORKER] Malicious endpoint quarantined and subsequent traffic blocked (INV-LEAK-003)"),
    ("REAP_WORKER", "[SP56:REAP_LEAK_WORKER] Leak worker PID 23 cleanly reaped by PID 1 supervisor"),
    ("LEAK_VERIFIED", "[SP56:LEAK_VERIFIED] SP-56 Network Leak Sentinel verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp56_leak():
    print("==================================================")
    print(" Ind OS SP-56 Network Leak Sentinel Verifier      ")
    print(" Target: Classification, Alerting & EL0          ")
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
    if "ASID: 23" not in log_content:
        print("❌ FAIL: ASID isolation missing for leak_worker PID 23")
        sys.exit(1)
    print("  ✓ Dual-granule (TG1=16KB, TG0=4KB) and ASID 23 isolation verified")

    # 5. Manifest generation
    print("\n[CHECK 5/5] Generating acceptance ratification manifest...")
    manifest_dir = "evidence/SP-56"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "acceptance_manifest.json")
    manifest_data = {
        "sprint": "SP-56",
        "milestone": "Network Leak Sentinel (REQ-AI-107)",
        "status": "PASSED & RATIFIED",
        "markers_verified": passed,
        "runtime_log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)
    print(f"  ✓ Manifest written to {manifest_file}")

    print("\n==================================================")
    print("  SP-56 LEAK SENTINEL ACCEPTANCE RATIFIED!        ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp56_leak()

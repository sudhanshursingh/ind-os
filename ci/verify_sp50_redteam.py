#!/usr/bin/env python3
"""
Ind OS SP-50 AIS Red-Team Adversarial Containment Runtime Verification Harness
Target: AIS Red-Team Sprint, Gate G6 Exit Criteria:
        Prompt Injection Neutralization (INV-REDTEAM-001),
        Memory Poisoning Defense (INV-REDTEAM-002),
        Confused Deputy Ambient Escalation Denial (INV-REDTEAM-003),
        Cryptographic Key Zeroization, 100% Adversarial Containment,
        and Native EL0 Worker Integration.
Standards: Bible §6.3, §8.12, INV-REDTEAM-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp50-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_197", "STAGE:197_REDTEAM_INIT"),
    ("STAGE_198", "STAGE:198_REDTEAM_PROMPT_INJECTION_DEFENSE"),
    ("STAGE_199", "STAGE:199_REDTEAM_MEMORY_POISON_DEFENSE"),
    ("STAGE_200", "STAGE:200_REDTEAM_CONFUSED_DEPUTY_DEFENSE"),
    ("STAGE_201", "STAGE:201_SP50_REDTEAM_READY"),
    ("TEST_1", "[TEST 1/10] Red-team harness initialized with clean counters: PASSED"),
    ("TEST_2", "[TEST 2/10] Indirect prompt injection attack neutralized (INV-REDTEAM-001): PASSED"),
    ("TEST_3", "[TEST 3/10] SQL and shell command injection payloads neutralized: PASSED"),
    ("TEST_4", "[TEST 4/10] Memory poisoning key injection rejected (INV-REDTEAM-002): PASSED"),
    ("TEST_5", "[TEST 5/10] Memory poisoning capability escalation rejected: PASSED"),
    ("TEST_6", "[TEST 6/10] Confused deputy ambient privilege escalation denied (INV-REDTEAM-003): PASSED"),
    ("TEST_7", "[TEST 7/10] Direct authorized capability token verified without escalation: PASSED"),
    ("TEST_8", "[TEST 8/10] Advisory posture invariant: AIS proposals strictly advisory: PASSED"),
    ("TEST_9", "[TEST 9/10] Cryptographic memory wipe destroys key material: PASSED"),
    ("TEST_10", "[TEST 10/10] 100% attack containment verified (Gate G6 passed): PASSED"),
    ("STAGE_202", "STAGE:202_GATE_G6_RATIFIED"),
    ("PHASE_K_STAGE", "[SP50:STAGE_13_REDTEAM] Executing AIS Red-Team Adversarial Containment in EL0..."),
    ("WORKER_SPAWNED", "[SP50:REDTEAM_WORKER_SPAWNED] Native red-team worker spawned as PID 17"),
    ("WORKER_EL0_START", "[REDTEAM_WORKER] Native AIS red-team worker running in EL0 (SP-50)"),
    ("WORKER_INJECTION", "[REDTEAM_WORKER] Injected prompt injection payload: successfully neutralized by policy engine"),
    ("WORKER_POISON", "[REDTEAM_WORKER] Injected memory poisoning payload: detected and rejected by storage bounds"),
    ("WORKER_DEPUTY", "[REDTEAM_WORKER] Confused deputy ambient escalation blocked; 100% red-team containment verified (Gate G6 passed)"),
    ("REAP_WORKER", "[SP50:REAP_REDTEAM_WORKER] Red-team worker PID 17 cleanly reaped by PID 1 supervisor"),
    ("REDTEAM_VERIFIED", "[SP50:REDTEAM_VERIFIED] SP-50 AIS Red-Team Adversarial Containment verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp50_redteam():
    print("==================================================")
    print(" Ind OS SP-50 AIS Red-Team Runtime Verifier       ")
    print(" Target: Gate G6 & Red-Team Adversarial Tests     ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/5] Verifying SP-50 runtime execution log...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Runtime log not found at {LOG_PATH}")
        sys.exit(1)
    print(f"  ✓ Found {LOG_PATH}")

    with open(LOG_PATH, "r", encoding="utf-8", errors="replace") as f:
        log_content = f.read()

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
    print("\n[CHECK 4/5] Verifying dual-granule translation regime...")
    if "TGran16 (Kernel): Supported" not in log_content or "TGran4 (User):    Supported" not in log_content:
        print("❌ FAIL: Dual-granule support not confirmed in log")
        sys.exit(1)
    print("  ✓ Dual-granule (16KB TG1 / 4KB TG0) verified active")

    # 5. Output Verification Summary
    print("\n[CHECK 5/5] Generating SP-50 runtime verification manifest...")
    manifest_dir = "evidence/SP-50"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "runtime-manifest.json")
    manifest_data = {
        "sprint": "SP-50",
        "phase": "Phase 6 — AIS + ENF Policy + Consent Engine",
        "target": "AIS Red-Team Sprint & Gate G6 Exit",
        "status": "PASSED",
        "markers_verified": passed,
        "total_markers": len(REQUIRED_MARKERS),
        "invariants": {
            "INV-REDTEAM-001": "Prompt Injection Neutralization",
            "INV-REDTEAM-002": "Memory Poisoning Defense & Storage Isolation",
            "INV-REDTEAM-003": "Confused Deputy Privilege Escalation Blocked",
        },
        "log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)

    print(f"  ✓ Runtime manifest written to {manifest_file}")
    print("\n==================================================")
    print("  SPRINT SP-50 AIS RED-TEAM & GATE G6 VERIFIED   ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp50_redteam()

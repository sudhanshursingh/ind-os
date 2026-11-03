#!/usr/bin/env python3
"""
Ind OS SP-59 Reliability & SBOM Acceptance Verifier
Target: Adversarial Pen-Testing (INV-REL-001), CycloneDX SBOM (INV-REL-002),
        Gate G7 Preflight (INV-REL-003), and Native EL0 Integration.
Standards: Bible §8.13, Table 19.2, INV-REL-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp59-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_243", "STAGE:243_RELIABILITY_V3_INIT"),
    ("STAGE_244", "STAGE:244_ADVERSARIAL_NETWORK_PEN_TEST"),
    ("STAGE_245", "STAGE:245_PHASE7_SBOM_VERIFICATION"),
    ("STAGE_246", "STAGE:246_GATE_G7_PREFLIGHT_READINESS"),
    ("STAGE_247", "STAGE:247_SP59_RELIABILITY_READY"),
    ("TEST_1", "[TEST 1/10] Adversarial network penetration testing harness initialized (INV-REL-001): PASSED"),
    ("TEST_2", "[TEST 2/10] Socket buffer overflow attempt neutralized via bounded static buffer pools: PASSED"),
    ("TEST_3", "[TEST 3/10] Update manifest spoof attempt neutralized via 2-of-3 threshold signing check: PASSED"),
    ("TEST_4", "[TEST 4/10] Covert exfiltration attempt neutralized via Leak Sentinel quarantine: PASSED"),
    ("TEST_5", "[TEST 5/10] Fake certificate injection attempt neutralized via trust anchor pinning: PASSED"),
    ("TEST_6", "[TEST 6/10] All 4/4 adversarial network attack vectors neutralized with zero TCB compromise (INV-REL-001): PASSED"),
    ("TEST_7", "[TEST 7/10] Software Bill of Materials audited: zero external crates in TCB (Rule N-01): PASSED"),
    ("TEST_8", "[TEST 8/10] Non-TCB userspace cryptography posture verified per DEC-004 / DEF-004 (INV-REL-002): PASSED"),
    ("TEST_9", "[TEST 9/10] Preflight readiness verified across all Phase 7 sprints SP-51 through SP-58: PASSED"),
    ("TEST_10", "[TEST 10/10] Gate G7 exit criteria confirmed: update rollback, firewall, sentinel, and crypto (INV-REL-003): PASSED"),
    ("PHASE_T_STAGE", "[SP59:STAGE_22_RELIABILITY] Executing Reliability & SBOM Verification in EL0..."),
    ("WORKER_SPAWNED", "[SP59:RELIABILITY_WORKER_SPAWNED] Native reliability worker spawned as PID 26"),
    ("WORKER_EL0_START", "[RELIABILITY_WORKER] Native reliability & SBOM worker running in EL0 (SP-59)"),
    ("WORKER_PEN_TEST", "[RELIABILITY_WORKER] Adversarial penetration tests neutralized (INV-REL-001)"),
    ("WORKER_SBOM", "[RELIABILITY_WORKER] Phase 7 CycloneDX SBOM verified with 0 external TCB crates (INV-REL-002)"),
    ("WORKER_PREFLIGHT", "[RELIABILITY_WORKER] Gate G7 preflight audit readiness ratified (INV-REL-003)"),
    ("REAP_WORKER", "[SP59:REAP_RELIABILITY_WORKER] Reliability worker PID 26 cleanly reaped by PID 1 supervisor"),
    ("RELIABILITY_VERIFIED", "[SP59:RELIABILITY_VERIFIED] SP-59 Reliability & SBOM verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp59_reliability():
    print("==================================================")
    print(" Ind OS SP-59 Reliability Acceptance Verifier    ")
    print(" Target: Pen-Testing, CycloneDX SBOM & EL0        ")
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
    if "ASID: 26" not in log_content:
        print("❌ FAIL: ASID isolation missing for reliability_worker PID 26")
        sys.exit(1)
    print("  ✓ Dual-granule (TG1=16KB, TG0=4KB) and ASID 26 isolation verified")

    # 5. Manifest generation
    print("\n[CHECK 5/5] Generating acceptance ratification manifest...")
    manifest_dir = "evidence/SP-59"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "acceptance_manifest.json")
    manifest_data = {
        "sprint": "SP-59",
        "milestone": "Reliability & SBOM Audit (Gate G7 Preflight)",
        "status": "PASSED & RATIFIED",
        "markers_verified": passed,
        "runtime_log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)
    print(f"  ✓ Manifest written to {manifest_file}")

    print("\n==================================================")
    print("  SP-59 RELIABILITY ACCEPTANCE RATIFIED!          ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp59_reliability()

#!/usr/bin/env python3
"""
Ind OS SP-60 Compositor & Display Server Acceptance Verifier
Target: Compositor Engine (INV-COMP-001), Bounded Damage Tracking (INV-COMP-002),
        Anti-Overlay Consent Protection (INV-COMP-003, INV-COMP-004), and Native EL0 Integration.
Standards: Bible §8.14, Table 19.2, REQ-UX-301, INV-COMP-001..004, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp60-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_249", "STAGE:249_COMPOSITOR_INIT"),
    ("STAGE_250", "STAGE:250_COMPOSITOR_CAPABILITY_GATING"),
    ("STAGE_251", "STAGE:251_COMPOSITOR_DAMAGE_TRACKING"),
    ("STAGE_252", "STAGE:252_COMPOSITOR_ANTI_OVERLAY_INPUT_ROUTING"),
    ("STAGE_253", "STAGE:253_SP60_COMPOSITOR_READY"),
    ("TEST_1", "[TEST 1/10] Compositor engine initialized with zero windows (INV-COMP-001): PASSED"),
    ("TEST_2", "[TEST 2/10] Unprivileged surface creation denied without CAP_DISPLAY_RENDER (INV-COMP-001): PASSED"),
    ("TEST_3", "[TEST 3/10] Normal window created with CAP_DISPLAY_RENDER (INV-COMP-001): PASSED"),
    ("TEST_4", "[TEST 4/10] Unprivileged system overlay creation denied without CAP_DISPLAY_OVERLAY (INV-COMP-003): PASSED"),
    ("TEST_5", "[TEST 5/10] Privileged system overlay created above SYSTEM_OVERLAY_Z_BASE (INV-COMP-003): PASSED"),
    ("TEST_6", "[TEST 6/10] Bounded damage tracking with zero heap allocation in render path (INV-COMP-002): PASSED"),
    ("TEST_7", "[TEST 7/10] Vsync frame composition clears damage queue and increments frame counter (INV-COMP-002): PASSED"),
    ("TEST_8", "[TEST 8/10] Input event routing strictly targets topmost overlay window (INV-COMP-003, INV-COMP-004): PASSED"),
    ("TEST_9", "[TEST 9/10] Input event routing targets normal window when outside overlay bounds (INV-COMP-004): PASSED"),
    ("TEST_10", "[TEST 10/10] Sprint SP-60 DoD and REQ-UX-301 ratified: PASSED"),
    ("PHASE_U_STAGE", "[SP60:STAGE_23_COMPOSITOR] Executing Compositor & Display Server in EL0..."),
    ("WORKER_SPAWNED", "[SP60:COMPOSITOR_WORKER_SPAWNED] Native compositor worker spawned as PID 27"),
    ("WORKER_EL0_START", "[COMPOSITOR_WORKER] Native compositor & display server worker running in EL0 (SP-60)"),
    ("WORKER_SURFACE", "[COMPOSITOR_WORKER] Window surface created with CAP_DISPLAY_RENDER via syscall (INV-COMP-001)"),
    ("WORKER_DAMAGE", "[COMPOSITOR_WORKER] Bounded damage region posted and vsync composed (INV-COMP-002)"),
    ("WORKER_ANTI_OVERLAY", "[COMPOSITOR_WORKER] Anti-overlay unforgeable consent surface verified (INV-COMP-003, INV-COMP-004)"),
    ("REAP_WORKER", "[SP60:REAP_COMPOSITOR_WORKER] Compositor worker PID 27 cleanly reaped by PID 1 supervisor"),
    ("COMPOSITOR_VERIFIED", "[SP60:COMPOSITOR_VERIFIED] SP-60 Compositor & Display Server verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp60_compositor():
    print("==================================================")
    print(" Ind OS SP-60 Compositor Acceptance Verifier     ")
    print(" Target: Display Server, Damage Tracking & EL0   ")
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
    if "ASID: 27" not in log_content:
        print("❌ FAIL: ASID isolation missing for compositor_worker PID 27")
        sys.exit(1)
    print("  ✓ Dual-granule (TG1=16KB, TG0=4KB) and ASID 27 isolation verified")

    # 5. Manifest generation
    print("\n[CHECK 5/5] Generating acceptance ratification manifest...")
    manifest_dir = "evidence/SP-60"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "acceptance_manifest.json")
    manifest_data = {
        "sprint": "SP-60",
        "milestone": "Compositor & Display Server (User Mode, Capability-Fed)",
        "status": "PASSED & RATIFIED",
        "markers_verified": passed,
        "runtime_log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)
    print(f"  ✓ Manifest written to {manifest_file}")

    print("\n==================================================")
    print("  SP-60 COMPOSITOR ACCEPTANCE RATIFIED!           ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp60_compositor()

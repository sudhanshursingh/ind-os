#!/usr/bin/env python3
"""
Ind OS SP-57 Network Interoperability Runtime Verification Harness
Target: Capability-Gated NFTP (INV-NET-INTEROP-001), Authenticated Remote Shell (INV-NET-INTEROP-002),
        Diagnostic Loopback (INV-NET-INTEROP-003), and Native EL0 Integration.
Standards: Bible §6.3, §8.13, Table 19.2, INV-NET-INTEROP-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp57-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_233", "STAGE:233_NET_INTEROP_INIT"),
    ("STAGE_234", "STAGE:234_NET_FILE_TRANSFER_CAPABILITY_GATING"),
    ("STAGE_235", "STAGE:235_NET_REMOTE_SHELL_AUTHENTICATION"),
    ("STAGE_236", "STAGE:236_NET_LOOPBACK_DIAGNOSTIC"),
    ("STAGE_237", "STAGE:237_SP57_INTEROP_READY"),
    ("TEST_1", "[TEST 1/10] Network file transfer engine initialized with required capability tokens: PASSED"),
    ("TEST_2", "[TEST 2/10] Unauthorized read without KERNEL_REQUIRED_FILE_READ_CAP denied (INV-NET-INTEROP-001): PASSED"),
    ("TEST_3", "[TEST 3/10] Authorized read with valid capability token returns file data: PASSED"),
    ("TEST_4", "[TEST 4/10] Unauthorized write without KERNEL_REQUIRED_FILE_WRITE_CAP denied: PASSED"),
    ("TEST_5", "[TEST 5/10] Authorized write with valid capability token processed with Ack: PASSED"),
    ("TEST_6", "[TEST 6/10] Remote shell rejects command before authentication (INV-NET-INTEROP-002): PASSED"),
    ("TEST_7", "[TEST 7/10] Remote shell rejects invalid authentication token: PASSED"),
    ("TEST_8", "[TEST 8/10] Remote shell successfully authenticates with KERNEL_NETSHELL_AUTH_SECRET: PASSED"),
    ("TEST_9", "[TEST 9/10] Authenticated remote shell executes bounded privilege commands: PASSED"),
    ("TEST_10", "[TEST 10/10] Loopback diagnostic bus ping/pong bidirectional test succeeds (INV-NET-INTEROP-003): PASSED"),
    ("PHASE_R_STAGE", "[SP57:STAGE_20_INTEROP] Executing Network Interop in EL0..."),
    ("WORKER_SPAWNED", "[SP57:INTEROP_WORKER_SPAWNED] Native interop worker spawned as PID 24"),
    ("WORKER_EL0_START", "[INTEROP_WORKER] Native network interop worker running in EL0 (SP-57)"),
    ("WORKER_NFTP_CAP", "[INTEROP_WORKER] NFTP file transfer capability gating verified via syscall (INV-NET-INTEROP-001)"),
    ("WORKER_SHELL_EXEC", "[INTEROP_WORKER] Authenticated remote shell session executed via syscall (INV-NET-INTEROP-002)"),
    ("WORKER_LOOPBACK", "[INTEROP_WORKER] Loopback diagnostic ping/pong verified (INV-NET-INTEROP-003)"),
    ("REAP_WORKER", "[SP57:REAP_INTEROP_WORKER] Interop worker PID 24 cleanly reaped by PID 1 supervisor"),
    ("INTEROP_VERIFIED", "[SP57:INTEROP_VERIFIED] SP-57 Network Interop verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp57_interop():
    print("==================================================")
    print(" Ind OS SP-57 Network Interop Acceptance Verifier ")
    print(" Target: NFTP, Shell, Loopback & EL0             ")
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
    if "ASID: 24" not in log_content:
        print("❌ FAIL: ASID isolation missing for interop_worker PID 24")
        sys.exit(1)
    print("  ✓ Dual-granule (TG1=16KB, TG0=4KB) and ASID 24 isolation verified")

    # 5. Manifest generation
    print("\n[CHECK 5/5] Generating acceptance ratification manifest...")
    manifest_dir = "evidence/SP-57"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "acceptance_manifest.json")
    manifest_data = {
        "sprint": "SP-57",
        "milestone": "Network Interoperability (NFTP, Remote Shell, Loopback)",
        "status": "PASSED & RATIFIED",
        "markers_verified": passed,
        "runtime_log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)
    print(f"  ✓ Manifest written to {manifest_file}")

    print("\n==================================================")
    print("  SP-57 NETWORK INTEROP ACCEPTANCE RATIFIED!      ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp57_interop()

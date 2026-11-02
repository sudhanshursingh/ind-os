#!/usr/bin/env python3
"""
Ind OS SP-51 Network Stack Core Runtime Verification Harness
Target: Ethernet/IPv4/TCP/UDP subset, Socket Capabilities (INV-NET-001),
        RFC 1071 checksum (INV-NET-002), Socket Table isolation (INV-NET-003),
        TCP 3-way handshake (REQ-KRN-110), and Native EL0 Integration.
Standards: Bible §8.13, REQ-KRN-110, INV-NET-001..003, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp51-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_203", "STAGE:203_NET_CORE_INIT"),
    ("STAGE_204", "STAGE:204_NET_PACKET_FRAME_PARSING"),
    ("STAGE_205", "STAGE:205_NET_SOCKET_CAPABILITY_TOKEN"),
    ("STAGE_206", "STAGE:206_NET_TCP_STATE_MACHINE"),
    ("STAGE_207", "STAGE:207_SP51_NET_READY"),
    ("TEST_1", "[TEST 1/10] Interface binding and address configuration (10.0.2.15): PASSED"),
    ("TEST_2", "[TEST 2/10] Ethernet frame header parsing and EtherType dispatch: PASSED"),
    ("TEST_3", "[TEST 3/10] IPv4 header validation and RFC 1071 checksum verification: PASSED"),
    ("TEST_4", "[TEST 4/10] Corrupted checksum frame rejection and quarantine: PASSED"),
    ("TEST_5", "[TEST 5/10] Ambient socket creation denied without CAP_NET_SOCKET: PASSED"),
    ("TEST_6", "[TEST 6/10] Port binding with CAP_NET_BIND and PortInUse conflict resolution: PASSED"),
    ("TEST_7", "[TEST 7/10] Non-bypassable socket table and namespace isolation (INV-NET-003): PASSED"),
    ("TEST_8", "[TEST 8/10] TCP 3-way handshake simulation and Established state transition: PASSED"),
    ("TEST_9", "[TEST 9/10] Zero-allocation bounded buffer transmission and reception: PASSED"),
    ("TEST_10", "[TEST 10/10] Sprint SP-51 DoD and REQ-KRN-110 fully ratified: PASSED"),
    ("PHASE_L_STAGE", "[SP51:STAGE_14_NET] Executing Network Stack Core in EL0..."),
    ("WORKER_SPAWNED", "[SP51:NET_WORKER_SPAWNED] Native network worker spawned as PID 18"),
    ("WORKER_EL0_START", "[NET_WORKER] Native network stack core worker running in EL0 (SP-51)"),
    ("WORKER_SOCKET", "[NET_WORKER] Socket created with capability token and bound to port 8080 (INV-NET-001)"),
    ("WORKER_TCP", "[NET_WORKER] TCP connection simulated and Established state verified (REQ-KRN-110)"),
    ("WORKER_SEND", "[NET_WORKER] Bounded frame buffer transmitted; zero ambient authority verified (INV-NET-002, INV-NET-003)"),
    ("REAP_WORKER", "[SP51:REAP_NET_WORKER] Network worker PID 18 cleanly reaped by PID 1 supervisor"),
    ("NET_VERIFIED", "[SP51:NET_VERIFIED] SP-51 Network Stack Core verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp51_net():
    print("==================================================")
    print(" Ind OS SP-51 Network Stack Core Runtime Verifier ")
    print(" Target: Sockets as Capabilities & TCP FSM       ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/5] Verifying SP-51 runtime execution log...")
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
    print("\n[CHECK 5/5] Generating SP-51 runtime verification manifest...")
    manifest_dir = "evidence/SP-51"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "runtime-manifest.json")
    manifest_data = {
        "sprint": "SP-51",
        "phase": "Phase 7 — Network + Updates + Service Completion",
        "target": "Network Stack Core (REQ-KRN-110)",
        "status": "PASSED",
        "markers_verified": passed,
        "total_markers": len(REQUIRED_MARKERS),
        "invariants": {
            "INV-NET-001": "Sockets as Capability Tokens",
            "INV-NET-002": "Bounded Zero-Allocation Packet Pools & RFC 1071 Checksums",
            "INV-NET-003": "Non-Bypassable Socket Table & Namespace Isolation",
        },
        "log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)

    print(f"  ✓ Runtime manifest written to {manifest_file}")
    print("\n==================================================")
    print("  SPRINT SP-51 NETWORK STACK CORE VERIFIED        ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp51_net()

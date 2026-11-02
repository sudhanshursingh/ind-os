#!/usr/bin/env python3
"""
Ind OS SP-53 Network Services Runtime Verification Harness
Target: In-Kernel Firewall (INV-FW-001, INV-FW-002), DHCP State Machine (INV-DHCP-001),
        DNS Anti-Spoof Resolution (INV-DNS-001), and Native EL0 Integration.
Standards: Bible §8.13, INV-FW-001..002, INV-DHCP-001, INV-DNS-001, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp53-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_213", "STAGE:213_FIREWALL_INIT"),
    ("STAGE_214", "STAGE:214_FIREWALL_CAPABILITY_GATING"),
    ("STAGE_215", "STAGE:215_DHCP_LEASE_NEGOTIATION"),
    ("STAGE_216", "STAGE:216_DNS_CLIENT_RESOLUTION"),
    ("STAGE_217", "STAGE:217_SP53_NET_SERVICES_READY"),
    ("TEST_1", "[TEST 1/10] In-kernel firewall initialized with default-deny inbound posture (INV-FW-001): PASSED"),
    ("TEST_2", "[TEST 2/10] Unprivileged modification rejected without CAP_NET_FIREWALL_ADMIN (INV-FW-002): PASSED"),
    ("TEST_3", "[TEST 3/10] Privileged rule addition succeeds with CAP_NET_FIREWALL_ADMIN (INV-FW-002): PASSED"),
    ("TEST_4", "[TEST 4/10] Inbound traffic matching allow rule permitted: PASSED"),
    ("TEST_5", "[TEST 5/10] Inbound traffic without matching allow rule denied (INV-FW-001): PASSED"),
    ("TEST_6", "[TEST 6/10] Outbound traffic default-allow verified (INV-FW-001): PASSED"),
    ("TEST_7", "[TEST 7/10] Rule removal with capability gating verified (INV-FW-002): PASSED"),
    ("TEST_8", "[TEST 8/10] DHCP Discover/Offer/Request/Ack 4-way handshake state machine (INV-DHCP-001): PASSED"),
    ("TEST_9", "[TEST 9/10] DNS resolution and anti-spoof transaction ID verification (INV-DNS-001): PASSED"),
    ("TEST_10", "[TEST 10/10] DNS spoofed response rejected on transaction ID mismatch (INV-DNS-001): PASSED"),
    ("PHASE_N_STAGE", "[SP53:STAGE_16_NET_SERVICES] Executing Network Services in EL0..."),
    ("WORKER_SPAWNED", "[SP53:NETSERVICE_WORKER_SPAWNED] Native network service worker spawned as PID 20"),
    ("WORKER_EL0_START", "[NETSERVICE_WORKER] Native network service worker running in EL0 (SP-53)"),
    ("WORKER_FW_DENY", "[NETSERVICE_WORKER] Firewall default-deny policy verified via syscall (INV-FW-001)"),
    ("WORKER_FW_RULE", "[NETSERVICE_WORKER] Capability-gated firewall rule installed via syscall (INV-FW-002)"),
    ("WORKER_DNS_RESOLVE", "[NETSERVICE_WORKER] Hostname resolved via anti-spoof DNS client (INV-DNS-001)"),
    ("REAP_WORKER", "[SP53:REAP_NETSERVICE_WORKER] Network service worker PID 20 cleanly reaped by PID 1 supervisor"),
    ("NET_SERVICES_VERIFIED", "[SP53:NET_SERVICES_VERIFIED] SP-53 Network Services verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp53_net():
    print("==================================================")
    print(" Ind OS SP-53 Network Services Acceptance Verifier")
    print(" Target: DNS, DHCP, In-Kernel Firewall, and EL0   ")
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
    if "ASID: 20" not in log_content:
        print("❌ FAIL: ASID isolation missing for netservice_worker PID 20")
        sys.exit(1)
    print("  ✓ Dual-granule (TG1=16KB, TG0=4KB) and ASID 20 isolation verified")

    # 5. Manifest generation
    print("\n[CHECK 5/5] Generating acceptance ratification manifest...")
    manifest_dir = "evidence/SP-53"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "acceptance_manifest.json")
    manifest_data = {
        "sprint": "SP-53",
        "milestone": "DNS, DHCP, and In-Kernel Firewall",
        "status": "PASSED & RATIFIED",
        "markers_verified": passed,
        "runtime_log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)
    print(f"  ✓ Manifest written to {manifest_file}")

    print("\n==================================================")
    print("  SP-53 NETWORK SERVICES ACCEPTANCE RATIFIED!     ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp53_net()

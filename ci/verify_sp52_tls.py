#!/usr/bin/env python3
"""
Ind OS SP-52 TLS Integration Runtime Verification Harness
Target: DEF-004 / DEC-004 Userspace Non-TCB Posture, TLS 1.3 Record Layer,
        Pinned AEAD Cipher Negotiation (INV-TLS-002), Trust Anchor Verification (INV-TLS-003),
        Capability-Gated TLS Stream (INV-TLS-001), and Native EL0 Integration.
Standards: Bible §8.13, DEF-004, DEC-004, REQ-SEC-102, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp52-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_208", "STAGE:208_TLS_SUBSYSTEM_INIT"),
    ("STAGE_209", "STAGE:209_TLS13_HANDSHAKE_FRAMING"),
    ("STAGE_210", "STAGE:210_TLS_CERTIFICATE_VERIFICATION"),
    ("STAGE_211", "STAGE:211_TLS_STREAM_CAPABILITY_ISOLATION"),
    ("STAGE_212", "STAGE:212_SP52_TLS_READY"),
    ("TEST_1", "[TEST 1/10] DEF-004 / DEC-004 non-TCB userspace cryptography posture verified: PASSED"),
    ("TEST_2", "[TEST 2/10] TLS 1.3 ClientHello framing with SNI extension verified: PASSED"),
    ("TEST_3", "[TEST 3/10] AEAD cipher suite negotiation (AES-128-GCM and ChaCha20-Poly1305): PASSED"),
    ("TEST_4", "[TEST 4/10] Rejection of legacy/weak ciphers and downgrade attacks (INV-TLS-002): PASSED"),
    ("TEST_5", "[TEST 5/10] Trust anchor root certificate verification with FNV fingerprinting: PASSED"),
    ("TEST_6", "[TEST 6/10] Anti-tamper certificate rejection on byte alteration: PASSED"),
    ("TEST_7", "[TEST 7/10] Rogue domain and SAN mismatch rejection (INV-TLS-003): PASSED"),
    ("TEST_8", "[TEST 8/10] Non-TCB TLS stream capability gating (INV-TLS-001): PASSED"),
    ("TEST_9", "[TEST 9/10] Zero crypto parsing logic inside microkernel TCB: PASSED"),
    ("TEST_10", "[TEST 10/10] Sprint SP-52 DoD and ADR-004 posture ratified: PASSED"),
    ("PHASE_M_STAGE", "[SP52:STAGE_15_TLS] Executing TLS Integration in EL0..."),
    ("WORKER_SPAWNED", "[SP52:TLS_WORKER_SPAWNED] Native TLS worker spawned as PID 19"),
    ("WORKER_EL0_START", "[TLS_WORKER] Native TLS integration worker running in EL0 (SP-52)"),
    ("WORKER_CLIENT_HELLO", "[TLS_WORKER] Formatted TLS 1.3 ClientHello with SNI and pinned AEAD suites (INV-TLS-002)"),
    ("WORKER_STREAM", "[TLS_WORKER] Authenticated TLS 1.3 stream payload transmitted in userspace (INV-TLS-001)"),
    ("WORKER_TRUST", "[TLS_WORKER] Trust anchor certificate validated and DEF-004 posture verified (INV-TLS-003)"),
    ("REAP_WORKER", "[SP52:REAP_TLS_WORKER] TLS worker PID 19 cleanly reaped by PID 1 supervisor"),
    ("TLS_VERIFIED", "[SP52:TLS_VERIFIED] SP-52 TLS Integration verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp52_tls():
    print("==================================================")
    print(" Ind OS SP-52 TLS Integration Runtime Verifier    ")
    print(" Target: DEF-004 / DEC-004 & TLS 1.3 FSM         ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/5] Verifying SP-52 runtime execution log...")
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
    print("\n[CHECK 5/5] Generating SP-52 runtime verification manifest...")
    manifest_dir = "evidence/SP-52"
    os.makedirs(manifest_dir, exist_ok=True)
    manifest_file = os.path.join(manifest_dir, "runtime-manifest.json")
    manifest_data = {
        "sprint": "SP-52",
        "phase": "Phase 7 — Network + Updates + Service Completion",
        "target": "TLS Integration (DEF-004, DEC-004)",
        "status": "PASSED",
        "markers_verified": passed,
        "total_markers": len(REQUIRED_MARKERS),
        "invariants": {
            "INV-TLS-001": "Non-TCB Userspace Isolation",
            "INV-TLS-002": "TLS 1.3 Record Layer & Pinned AEAD Ciphers",
            "INV-TLS-003": "Trust Anchor Verification & Tamper Rejection",
        },
        "log_sha256": hash_file(LOG_PATH),
    }
    with open(manifest_file, "w") as f:
        json.dump(manifest_data, f, indent=2)

    print(f"  ✓ Runtime manifest written to {manifest_file}")
    print("\n==================================================")
    print("  SPRINT SP-52 TLS INTEGRATION VERIFIED           ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp52_tls()

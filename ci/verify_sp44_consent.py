#!/usr/bin/env python3
"""
Ind OS SP-44 Consent UX & Broker v2 Runtime Verification Harness
Target: Consent Lifecycle, Interactive Prompts, Single-Use Tokens, Expiration,
        Revocation, Conflicting Standing Policies, Adversarial Tests, and Native EL0 Integration
Standards: Bible §6.3, §8.12, §10, §14, REQ-UX-301, REQ-AI-102, INV-CONSENT-001..002, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp44-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_167", "STAGE:167_CONSENT_V2_INIT"),
    ("STAGE_168", "STAGE:168_CONSENT_V2_PLAIN_NARRATIVE"),
    ("STAGE_169", "STAGE:169_CONSENT_V2_PROPOSAL_BINDING"),
    ("STAGE_170", "STAGE:170_CONSENT_V2_AUDIT_TRAIL"),
    ("STAGE_171", "STAGE:171_SP44_CONSENT_READY"),
    ("TEST_1", "[TEST 1/9] Single-use consent granted and consumed: PASSED"),
    ("TEST_2", "[TEST 2/9] Explicit denial blocks execution: PASSED"),
    ("TEST_3", "[TEST 3/9] Timed-out consent expires cleanly: PASSED"),
    ("TEST_4", "[TEST 4/9] User revocation invalidates active consent: PASSED"),
    ("TEST_5", "[TEST 5/9] Invalid consent reference rejected: PASSED"),
    ("TEST_6", "[TEST 6/9] Conflicting standing policy overrides consent: PASSED"),
    ("TEST_7", "[TEST 7/9] Unauthorized caller access rejected: PASSED"),
    ("TEST_8", "[TEST 8/9] 5 repeated consent lifecycle cycles: PASSED"),
    ("TEST_9", "[TEST 9/9] Side-effect-free dry-run simulation: PASSED"),
    ("PHASE_E_STAGE", "[SP44:STAGE_7_CONSENT] Executing Consent Flow v2 & Interactive Prompts in EL0..."),
    ("CONSENT_BROKER_READY", "[SP44:CONSENT_BROKER_READY] Consent broker initialized with plain-language synthesizer"),
    ("WORKER_SPAWNED", "[SP44:CONSENT_WORKER_SPAWNED] Native consent worker spawned as PID"),
    ("WORKER_EL0_START", "[CONSENT_WORKER] Native consent worker running in EL0 (SP-44)"),
    ("WORKER_PROMPT_REQ", "[CONSENT_WORKER] Created interactive consent prompt via SYS_CONSENT_REQUEST"),
    ("WORKER_RESPOND", "[CONSENT_WORKER] Interactive decision recorded via SYS_CONSENT_RESPOND"),
    ("WORKER_EXECUTE", "[CONSENT_WORKER] Successfully executed action with single-use consent token"),
    ("WORKER_REEXEC_DENIED", "[CONSENT_WORKER] Re-execution rejected (token consumed, non-ambient authority verified)"),
    ("REAP_WORKER", "[SP44:REAP_CONSENT_WORKER] Consent worker PID 11 cleanly reaped by PID 1 supervisor"),
    ("CONSENT_VERIFIED", "[SP44:CONSENT_VERIFIED] SP-44 Consent Flow v2 & Interactive Prompts verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp44_consent():
    print("==================================================")
    print(" Ind OS SP-44 Consent Broker v2 Runtime Verifier  ")
    print(" Target: Interactive Prompts & EL0 Integration   ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/6] Verifying SP-44 runtime execution log...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Runtime log missing at {LOG_PATH}")
        sys.exit(1)

    with open(LOG_PATH, "r") as f:
        log_content = f.read()
    print(f"  ✓ Found {LOG_PATH} ({len(log_content)} bytes, sha256: {hash_file(LOG_PATH)[:16]}...)")

    # 2. Check Acceptance Markers
    print("\n[CHECK 2/6] Verifying Consent Broker v2 & EL0 execution markers...")
    for label, marker in REQUIRED_MARKERS:
        if marker not in log_content:
            print(f"❌ FAIL: Required marker '{label}' missing from log: {marker}")
            sys.exit(1)
        print(f"  ✓ {label:<22} matched")

    # 3. Check for Kernel Panics & Unexpected Failures
    print("\n[CHECK 3/6] Verifying clean execution (no panics or unhandled exceptions)...")
    forbidden = ["[PANIC]", "panic!", "Unhandled lower EL exception", "denied syscall 14", "denied syscall 15", "denied syscall 16", "denied syscall 17"]
    for bad in forbidden:
        if bad in log_content:
            print(f"❌ FAIL: Detected forbidden sequence in log: {bad}")
            sys.exit(1)
    print("  ✓ Zero kernel panics or permission denials detected")

    # 4. Check Rule N-04 (Zero Unsafe Code in New Modules)
    print("\n[CHECK 4/6] Verifying Rule N-04: Zero unsafe code in new modules...")
    modules = [
        "kernel/src/userspace/consent_v2.rs",
        "kernel/src/userspace/runtime.rs",
        "userspace/ais/src/consent.rs",
    ]
    for mod_path in modules:
        if not os.path.exists(mod_path):
            print(f"❌ FAIL: Missing module: {mod_path}")
            sys.exit(1)
        with open(mod_path, "r") as f:
            for idx, line in enumerate(f, 1):
                clean_line = line.split("//")[0].strip()
                if "unsafe" in clean_line:
                    print(f"❌ FAIL: Rule N-04 violation: 'unsafe' found at {mod_path}:{idx}")
                    sys.exit(1)
        print(f"  ✓ {mod_path}: 0 unsafe blocks (pure safe Rust)")

    # 5. Check Rule N-01 (Zero External Dependencies)
    print("\n[CHECK 5/6] Verifying Rule N-01: Zero external dependencies...")
    with open("userspace/ais/Cargo.toml", "r") as f:
        cargo_toml = f.read()
    in_deps = False
    for line in cargo_toml.splitlines():
        line = line.strip()
        if line.startswith("[dependencies]"):
            in_deps = True
            continue
        if line.startswith("[") and in_deps:
            in_deps = False
        if in_deps and line and not line.startswith("#"):
            if "path =" not in line:
                print(f"❌ FAIL: Non-local dependency detected in userspace/ais/Cargo.toml: {line}")
                sys.exit(1)
    print("  ✓ userspace/ais/Cargo.toml: 100% pure in-tree workspace crates")

    # 6. Check Architectural Separation Budget (main.rs)
    print("\n[CHECK 6/6] Verifying kernel/src/main.rs line count budget...")
    main_path = "kernel/src/main.rs"
    with open(main_path, "r") as f:
        lines = f.readlines()
    line_count = len(lines)
    if line_count > 190:
        print(f"❌ FAIL: kernel/src/main.rs exceeds 190 lines (found {line_count} lines)")
        sys.exit(1)
    print(f"  ✓ kernel/src/main.rs is {line_count} lines (budget: <= 190 lines)")

    print(f"\n==================================================")
    print(f"  ALL SP-44 CONSENT RUNTIME CHECKS PASSED         ")
    print(f"==================================================")

if __name__ == "__main__":
    verify_sp44_consent()


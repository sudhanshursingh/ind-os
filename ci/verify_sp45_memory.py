#!/usr/bin/env python3
"""
Ind OS SP-45 Personal Memory Store Runtime Verification Harness
Target: Encrypted Scoped Memory, User-Editable Modification, Tombstoning,
        Cryptographic Zeroization, ENF-Enforced Retention, Durable Persistence,
        and Native EL0 Integration under PID 1 Supervisor
Standards: Bible §6.3, §8.12, §10, §14, REQ-AI-103, INV-MEM-001..002, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp45-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_172", "STAGE:172_MEMORY_STORE_INIT"),
    ("STAGE_173", "STAGE:173_MEMORY_STORE_SCOPED_ENCRYPTION"),
    ("STAGE_174", "STAGE:174_MEMORY_STORE_USER_EDITABLE"),
    ("STAGE_175", "STAGE:175_MEMORY_STORE_ENF_RETENTION"),
    ("STAGE_176", "STAGE:176_SP45_MEMORY_READY"),
    ("TEST_1", "[TEST 1/9] Encryption/decryption correctness: PASSED"),
    ("TEST_2", "[TEST 2/9] Ownership and cross-user isolation: PASSED"),
    ("TEST_3", "[TEST 3/9] Scope isolation verified: PASSED"),
    ("TEST_4", "[TEST 4/9] User-editable modification and re-encryption: PASSED"),
    ("TEST_5", "[TEST 5/9] Cryptographic zeroization upon deletion: PASSED"),
    ("TEST_6", "[TEST 6/9] ENF retention expiry enforced without model cooperation: PASSED"),
    ("TEST_7", "[TEST 7/9] Policy Engine v2 conflict resolution integration: PASSED"),
    ("TEST_8", "[TEST 8/9] Durable persistence & restore across reboot: PASSED"),
    ("TEST_9", "[TEST 9/9] Corrupted-record rejection via CRC32C: PASSED"),
    ("PHASE_F_STAGE", "[SP45:STAGE_8_MEMORY] Executing Personal Memory Store in EL0..."),
    ("MEMORY_STORE_READY", "[SP45:MEMORY_STORE_READY] Personal Memory Store initialized with ChaCha key-derivation"),
    ("WORKER_SPAWNED", "[SP45:MEMORY_WORKER_SPAWNED] Native memory worker spawned as PID"),
    ("WORKER_EL0_START", "[MEMORY_WORKER] Native personal memory worker running in EL0 (SP-45)"),
    ("WORKER_STORE", "[MEMORY_WORKER] Created encrypted memory record via SYS_MEM_STORE"),
    ("WORKER_RETRIEVE", "[MEMORY_WORKER] Successfully retrieved and decrypted memory via SYS_MEM_RETRIEVE"),
    ("WORKER_EDIT", "[MEMORY_WORKER] Successfully updated memory record via SYS_MEM_EDIT"),
    ("WORKER_DELETE", "[MEMORY_WORKER] Cryptographically wiped and zeroized memory via SYS_MEM_DELETE"),
    ("WORKER_ZEROIZATION", "[MEMORY_WORKER] Retrieval of wiped memory rejected (cryptographic zeroization verified)"),
    ("REAP_WORKER", "[SP45:REAP_MEMORY_WORKER] Memory worker PID 12 cleanly reaped by PID 1 supervisor"),
    ("MEMORY_VERIFIED", "[SP45:MEMORY_VERIFIED] SP-45 Personal Memory Store verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp45_memory():
    print("==================================================")
    print(" Ind OS SP-45 Personal Memory Store Verifier      ")
    print(" Target: Scoped Encryption, Retention & EL0 Tests ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/6] Verifying SP-45 runtime execution log...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Runtime log missing at {LOG_PATH}")
        sys.exit(1)

    with open(LOG_PATH, "r") as f:
        log_content = f.read()
    print(f"  ✓ Found {LOG_PATH} ({len(log_content)} bytes, sha256: {hash_file(LOG_PATH)[:16]}...)")

    # 2. Check Acceptance Markers
    print("\n[CHECK 2/6] Verifying Personal Memory Store & EL0 execution markers...")
    for label, marker in REQUIRED_MARKERS:
        if marker not in log_content:
            print(f"❌ FAIL: Required marker '{label}' missing from log: {marker}")
            sys.exit(1)
        print(f"  ✓ {label:<22} matched")

    # 3. Check for Kernel Panics & Unexpected Failures
    print("\n[CHECK 3/6] Verifying clean execution (no panics or unhandled exceptions)...")
    forbidden = ["[PANIC]", "panic!", "Unhandled lower EL exception", "denied syscall 18", "denied syscall 19", "denied syscall 20", "denied syscall 21"]
    for bad in forbidden:
        if bad in log_content:
            print(f"❌ FAIL: Detected forbidden sequence in log: {bad}")
            sys.exit(1)
    print("  ✓ Zero kernel panics or permission denials detected")

    # 4. Check Rule N-04 (Zero Unsafe Code in New Modules)
    print("\n[CHECK 4/6] Verifying Rule N-04: Zero unsafe code in new modules...")
    modules = [
        "kernel/src/userspace/memory_store.rs",
        "kernel/src/userspace/runtime.rs",
        "userspace/ais/src/memory.rs",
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
    print(f"  ALL SP-45 MEMORY RUNTIME CHECKS PASSED          ")
    print(f"==================================================")

if __name__ == "__main__":
    verify_sp45_memory()

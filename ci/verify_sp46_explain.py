#!/usr/bin/env python3
"""
Ind OS SP-46 Explanation Engine v1 & Adaptive Intent Runtime Verification Harness
Target: Action Provenance 5-Tuple, Verifiable "Why" Causal Reconstruction,
        Deterministic Intent Prediction with Confidence Thresholds,
        Policy/Consent Gating, Fallback Behaviors, and Native EL0 Integration
Standards: Bible §6.3, §8.12, §10, §14, REQ-AI-104, INV-EXPL-001..002, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp46-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_177", "STAGE:177_EXPLAIN_V1_INIT"),
    ("STAGE_178", "STAGE:178_EXPLAIN_V1_PROVENANCE_TUPLE"),
    ("STAGE_179", "STAGE:179_EXPLAIN_V1_RECONSTRUCT_CAUSALITY"),
    ("STAGE_180", "STAGE:180_EXPLAIN_V1_IMMUTABLE_LOG_BINDING"),
    ("STAGE_181", "STAGE:181_SP46_EXPLAIN_READY"),
    ("TEST_1", "[TEST 1/9] Deterministic intent classification and confidence scoring: PASSED"),
    ("TEST_2", "[TEST 2/9] Low-confidence threshold rejection & safe fallback: PASSED"),
    ("TEST_3", "[TEST 3/9] Unrecognized and malformed intent rejection: PASSED"),
    ("TEST_4", "[TEST 4/9] Standing policy override on AI prediction (Deny over Allow): PASSED"),
    ("TEST_5", "[TEST 5/9] Interactive consent escalation with single-use token binding: PASSED"),
    ("TEST_6", "[TEST 6/9] Complete 5-tuple action provenance generation (REQ-AI-104): PASSED"),
    ("TEST_7", "[TEST 7/9] Non-hallucinated 'Why' query causal reconstruction (INV-EXPL-002): PASSED"),
    ("TEST_8", "[TEST 8/9] Memory context enrichment without ambient bypass: PASSED"),
    ("TEST_9", "[TEST 9/9] Resource cleanup and zero-leak audit across repeated cycles: PASSED"),
    ("PHASE_G_STAGE", "[SP46:STAGE_9_EXPLAIN] Executing Explanation Engine v1 & Adaptive Intent in EL0..."),
    ("EXPLAIN_ENGINE_READY", "[SP46:EXPLAIN_ENGINE_READY] Explanation engine initialized with 5-tuple provenance tracker"),
    ("WORKER_SPAWNED", "[SP46:EXPLAIN_WORKER_SPAWNED] Native explain worker spawned as PID"),
    ("WORKER_EL0_START", "[EXPLAIN_WORKER] Native explain & adaptive intent worker running in EL0 (SP-46)"),
    ("WORKER_PREDICT", "[EXPLAIN_WORKER] Predicted typed intent deterministically via SYS_PREDICT_INTENT"),
    ("WORKER_EXPLAIN", "[EXPLAIN_WORKER] Reconstructed non-hallucinated causal explanation via SYS_EXPLAIN_ACTION"),
    ("WORKER_FALLBACK", "[EXPLAIN_WORKER] Low-confidence intent triggered fallback (no privileged bypass verified)"),
    ("REAP_WORKER", "[SP46:REAP_EXPLAIN_WORKER] Explain worker PID 13 cleanly reaped by PID 1 supervisor"),
    ("EXPLAIN_VERIFIED", "[SP46:EXPLAIN_VERIFIED] SP-46 Explanation Engine v1 & Adaptive Intent verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp46_explain():
    print("==================================================")
    print(" Ind OS SP-46 Explanation Engine v1 Verifier      ")
    print(" Target: Action Provenance, Why Query & EL0 Tests ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/6] Verifying SP-46 runtime execution log...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Runtime log missing at {LOG_PATH}")
        sys.exit(1)

    with open(LOG_PATH, "r") as f:
        log_content = f.read()
    print(f"  ✓ Found {LOG_PATH} ({len(log_content)} bytes, sha256: {hash_file(LOG_PATH)[:16]}...)")

    # 2. Check Acceptance Markers
    print("\n[CHECK 2/6] Verifying Explanation Engine & EL0 execution markers...")
    for label, marker in REQUIRED_MARKERS:
        if marker not in log_content:
            print(f"❌ FAIL: Required marker '{label}' missing from log: {marker}")
            sys.exit(1)
        print(f"  ✓ {label:<22} matched")

    # 3. Check for Kernel Panics & Unexpected Failures
    print("\n[CHECK 3/6] Verifying clean execution (no panics or unhandled exceptions)...")
    forbidden = ["[PANIC]", "panic!", "Unhandled lower EL exception", "denied syscall 22", "denied syscall 23"]
    for bad in forbidden:
        if bad in log_content:
            print(f"❌ FAIL: Detected forbidden sequence in log: {bad}")
            sys.exit(1)
    print("  ✓ Zero kernel panics or permission denials detected")

    # 4. Check Rule N-04 (Zero Unsafe Code in New Modules)
    print("\n[CHECK 4/6] Verifying Rule N-04: Zero unsafe code in new modules...")
    modules = [
        "kernel/src/userspace/explain_v1.rs",
        "kernel/src/userspace/runtime.rs",
        "userspace/ais/src/explain.rs",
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
    print(f"  ALL SP-46 EXPLAIN RUNTIME CHECKS PASSED         ")
    print(f"==================================================")

if __name__ == "__main__":
    verify_sp46_explain()


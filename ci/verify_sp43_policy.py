#!/usr/bin/env python3
"""
Ind OS SP-43 Policy Engine v2 & Standing Policies Runtime Verification Harness
Target: Standing policies lifecycle (INV-POL-001), Deterministic conflict resolution (INV-POL-002),
        Dry-run simulation (INV-POL-003), and Native EL0 Syscall Integration (SYS_POLICY_QUERY, SYS_POLICY_REVOKE)
Standards: Bible §6.3, §8.12, §10, §14, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp43-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("STAGE_162", "STAGE:162_POLICY_V2_INIT"),
    ("STAGE_163", "STAGE:163_POLICY_V2_FIRST_CLASS_OBJECT"),
    ("STAGE_164", "STAGE:164_POLICY_V2_CONFLICT_RESOLUTION"),
    ("STAGE_165", "STAGE:165_POLICY_V2_DRY_RUN_SIMULATION"),
    ("STAGE_166", "STAGE:166_SP43_POLICY_READY"),
    ("PHASE_D_STAGE", "[SP43:STAGE_6_POLICY] Executing Policy Engine v2 Standing Policies in EL0..."),
    ("CONFLICT_RESOLVED", "[SP43:CONFLICT_RESOLVED] Explicit Deny (prio 15) strictly overrides Allow (prio 10)"),
    ("DRY_RUN_VERIFIED", "[SP43:DRY_RUN_VERIFIED] Side-effect-free dry-run simulation verified"),
    ("DYNAMIC_REVOCATION", "[SP43:DYNAMIC_REVOCATION] Deny policy revoked; standing Allow policy reactivated live"),
    ("WORKER_SPAWNED", "[SP43:POLICY_WORKER_SPAWNED] Native policy worker spawned as PID"),
    ("WORKER_EL0_START", "[POLICY_WORKER] Native policy worker running in EL0 (SP-43)"),
    ("SYS_POLICY_QUERY", "[POLICY_WORKER] Successfully queried standing policy via SYS_POLICY_QUERY"),
    ("REAP_WORKER", "[SP43:REAP_POLICY_WORKER] Policy worker PID 10 cleanly reaped by PID 1 supervisor"),
    ("POLICY_VERIFIED", "[SP43:POLICY_VERIFIED] SP-43 Policy Engine v2 & Standing Policies verified live in EL0."),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp43_policy():
    print("==================================================")
    print(" Ind OS SP-43 Policy Engine v2 Runtime Verifier   ")
    print(" Target: Standing Policies & EL0 Integration     ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/6] Verifying SP-43 runtime execution log...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Runtime log missing at {LOG_PATH}")
        sys.exit(1)

    with open(LOG_PATH, "r") as f:
        log_content = f.read()
    print(f"  ✓ Found {LOG_PATH} ({len(log_content)} bytes, sha256: {hash_file(LOG_PATH)[:16]}...)")

    # 2. Check Acceptance Markers
    print("\n[CHECK 2/6] Verifying Policy Engine v2 & EL0 execution markers...")
    for label, marker in REQUIRED_MARKERS:
        if marker not in log_content:
            print(f"❌ FAIL: Required marker '{label}' missing from log: {marker}")
            sys.exit(1)
        print(f"  ✓ {label:<22} matched")

    # 3. Check for Kernel Panics & Permission Denials
    print("\n[CHECK 3/6] Verifying clean execution (no panics or unexpected denials)...")
    forbidden = ["[PANIC]", "panic!", "Unhandled lower EL exception", "denied syscall 12"]
    for bad in forbidden:
        if bad in log_content:
            print(f"❌ FAIL: Detected forbidden sequence in log: {bad}")
            sys.exit(1)
    print("  ✓ Zero kernel panics or permission denials detected")

    # 4. Check Rule N-04 (Zero Unsafe Code in New Modules)
    print("\n[CHECK 4/6] Verifying Rule N-04: Zero unsafe code in new modules...")
    modules = [
        "kernel/src/userspace/policy_v2.rs",
        "kernel/src/userspace/runtime.rs",
        "userspace/ais/src/policy.rs",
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
    print(f"  ALL SP-43 POLICY RUNTIME CHECKS PASSED          ")
    print(f"==================================================")

if __name__ == "__main__":
    verify_sp43_policy()


#!/usr/bin/env python3
"""
Ind OS SP-42 Persistent Init & Generic Process Lifecycle Verification Harness
Target: Persistent PID 1, Generic Process Spawning, Preemption, Isolation, Fault Containment & Zero-Leak Reclamation
Standards: Bible §8.8, §8.9, §10, §14, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json

LOG_PATH = "docs/evidence/sp42-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("INIT_COMPLETE", "[BOOT] IndK ARM64 Microkernel Initialization Complete."),
    ("SP42_RUNTIME_INIT", "[RUNTIME] Initializing Process Lifecycle Runtime (SP-42)..."),
    ("GENERIC_SPAWN_1", "spawn_process: created PID 1 ('init'"),
    ("GENERIC_SPAWN_2", "spawn_process: created PID 2 ('service'"),
    ("GENERIC_SPAWN_3", "spawn_process: created PID 3 ('cpu_worker'"),
    ("GENERIC_SPAWN_4", "spawn_process: created PID 4 ('fault_worker'"),
    ("INIT_SUPERVISOR", "[INIT]    Persistent PID 1 supervisor active in EL0"),
    ("SERVICE_CHILD", "[SERVICE] Child service worker active in EL0 (PID 2)"),
    ("CHILD_EXIT", "Child service worker completing lifecycle, exiting cleanly"),
    ("REAP_CHILD_1", "[INIT]    Reaped initial service child (PID 1 remaining alive)"),
    ("CPU_BOUND_START", "[CPU_WORKER] CPU-bound worker active (pure compute, zero yields)"),
    ("PREEMPTION_PROVEN", "[INIT]    PID 1 received CPU time during CPU worker preemption"),
    ("REAP_CPU_WORKER", "[INIT]    Reaped CPU-bound worker (preemption proven)"),
    ("ISOLATION_ATTEMPT", "[ISOLATION] Fault worker attempting invalid cross-process access..."),
    ("FAULT_CONTAINED", "triggered synchronous EL0 fault"),
    ("REAP_FAULT_CHILD", "[INIT]    Reaped faulting child process (isolation confirmed, fault contained)"),
    ("PID1_PERSISTENT", "[INIT]    PID 1 supervisor remaining active across all child lifecycles"),
    ("LIFECYCLE_STAGE", "[SP42:STAGE_5_LIFECYCLE] Executing Repeated Create/Exit/Reap Cycles and Resource Audit..."),
    ("LIFECYCLE_CYCLE_1", "Cycle 1/5: child PID 5 spawned, executed in EL0, and cleanly reaped"),
    ("LIFECYCLE_CYCLE_5", "Cycle 5/5: child PID 9 spawned, executed in EL0, and cleanly reaped"),
    ("ZERO_LEAK_AUDIT", "Zero-Leak Resource Reclamation:        VERIFIED (0 leaked caps, 0 zombies)"),
    ("SP42_VERIFIED", "SP-42 Persistent Init and Generic Process Lifecycle verified successfully"),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp42_lifecycle():
    print("==================================================")
    print(" Ind OS SP-42 Process Lifecycle Verifier          ")
    print(" Target: Persistent PID 1 & Generic Process Mgmt  ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/5] Verifying SP-42 runtime execution log...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Runtime log missing at {LOG_PATH}")
        sys.exit(1)

    with open(LOG_PATH, "r") as f:
        log_content = f.read()
    print(f"  ✓ Found {LOG_PATH} ({len(log_content)} bytes, sha256: {hash_file(LOG_PATH)[:16]}...)")

    # 2. Check Acceptance Markers
    print("\n[CHECK 2/5] Verifying persistent init and process lifecycle markers...")
    for label, marker in REQUIRED_MARKERS:
        if marker not in log_content:
            print(f"❌ FAIL: Required marker '{label}' missing from log: {marker}")
            sys.exit(1)
        print(f"  ✓ {label:<22} matched")

    # 3. Check for Kernel Panics
    print("\n[CHECK 3/5] Verifying failure containment (no kernel panics)...")
    forbidden = ["[PANIC]", "panic!", "Unhandled lower EL exception"]
    for bad in forbidden:
        if bad in log_content:
            print(f"❌ FAIL: Detected kernel panic in log: {bad}")
            sys.exit(1)
    print("  ✓ Zero kernel panics detected (EL0 fault was properly contained)")

    # 4. Check Rule N-04 (Zero Unsafe Code in New Modules)
    print("\n[CHECK 4/5] Verifying Rule N-04: Zero unsafe code in new modules...")
    modules = ["kernel/src/task/manager.rs", "kernel/src/userspace/runtime.rs"]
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

    # 5. Check Architectural Separation Budget
    print("\n[CHECK 5/5] Verifying kernel/src/main.rs line count budget...")
    main_path = "kernel/src/main.rs"
    with open(main_path, "r") as f:
        lines = f.readlines()
    line_count = len(lines)
    if line_count > 190:
        print(f"❌ FAIL: main.rs has {line_count} lines (budget <= 190 lines)")
        sys.exit(1)
    print(f"  ✓ kernel/src/main.rs: {line_count} lines (within modularity budget <= 190 lines)")

    print("\n==================================================")
    print(" ALL SP-42 LIFECYCLE CHECKS PASSED (5/5)           ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp42_lifecycle()


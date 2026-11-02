#!/usr/bin/env python3
"""
Ind OS SP-41 Autonomous Userspace Runtime Verification Harness
Target: Autonomous Native Userspace Runtime (PID 1 & PID 2 in EL0)
Standards: Bible §8.8, §8.9, §10, §14, Rule N-01, Rule N-04
"""

import os
import sys
import hashlib
import json
import subprocess

LOG_PATH = "docs/evidence/sp41-runtime.log"

REQUIRED_MARKERS = [
    ("BOOT_BANNER", "[BOOT] IndK ARM64 Microkernel Starting..."),
    ("INIT_COMPLETE", "[BOOT] IndK ARM64 Microkernel Initialization Complete."),
    ("RUNTIME_INIT", "[RUNTIME] Initializing Autonomous Userspace (SP-41)..."),
    ("CAP_SCOPES", "[INFO ] cap: Scoped capability namespaces armed"),
    ("SCHED_ENQUEUE", "Enqueuing native PID 1 ('init', ASID 1, Interactive) and PID 2 ('service', ASID 2, Interactive)"),
    ("SCHED_TRANSFER", "[RUNTIME] Transferring execution control to Preemptive Scheduler (EL0)..."),
    ("INIT_EL0_ACTIVE", "[INIT]    Autonomous native PID 1 (Init) active in EL0 userspace (ASID 1)"),
    ("INIT_GETPID", "[INIT]    Confirmed PID 1 identity via microkernel SYS_GETPID"),
    ("INIT_RESUMED", "[INIT]    PID 1 resumed after cooperative yield to service worker"),
    ("SERVICE_EL0_ACTIVE", "[SERVICE] Native service worker active in EL0 userspace (PID 2)"),
    ("SERVICE_GETPID", "[SERVICE] Confirmed PID 2 identity via microkernel SYS_GETPID"),
    ("SERVICE_HINT", "[SERVICE] Advisory scheduling hint LatencySensitive registered"),
    ("SERVICE_RESUMED", "[SERVICE] Service worker resumed after scheduler dispatch"),
    ("SERVICE_EXIT", "Process 2 ('service') exited with status 0"),
    ("INIT_EXIT", "Process 1 ('init') exited with status 0"),
    ("RUNTIME_CLEANUP", "[RUNTIME] All autonomous userspace processes terminated cleanly."),
    ("RUNTIME_HEALTHY", "[RUNTIME] Microkernel post-termination state: RESPONSIVE and HEALTHY."),
    ("RUNTIME_VERIFIED", "SP-41 Autonomous Userspace Runtime execution verified successfully"),
]

def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

def verify_sp41_runtime():
    print("==================================================")
    print(" Ind OS SP-41 Autonomous Userspace Runtime Verifier")
    print(" Target: Native PID 1 & PID 2 Execution in EL0    ")
    print("==================================================")

    # 1. Check Log Presence
    print("[CHECK 1/5] Verifying QEMU runtime execution log...")
    if not os.path.exists(LOG_PATH):
        print(f"❌ FAIL: Runtime log missing at {LOG_PATH}")
        sys.exit(1)
    
    with open(LOG_PATH, "r") as f:
        log_content = f.read()
    print(f"  ✓ Found {LOG_PATH} ({len(log_content)} bytes, sha256: {hash_file(LOG_PATH)[:16]}...)")

    # 2. Check Execution Markers
    print("\n[CHECK 2/5] Verifying autonomous userspace runtime execution markers...")
    for label, marker in REQUIRED_MARKERS:
        if marker not in log_content:
            print(f"❌ FAIL: Required marker '{label}' missing from log: {marker}")
            sys.exit(1)
        print(f"  ✓ {label:<20} matched")

    # 3. Check for Anomalies or Panics
    print("\n[CHECK 3/5] Verifying clean execution (no panics or faults)...")
    forbidden = ["[PANIC]", "panic!", "Unhandled lower EL exception", "Synchronous Exception"]
    for bad in forbidden:
        if bad in log_content:
            print(f"❌ FAIL: Detected anomalous pattern in log: {bad}")
            sys.exit(1)
    print("  ✓ Zero panics or unhandled exceptions detected")

    # 4. Check Rule N-04 (Zero Unsafe Code in kernel/src/userspace/runtime.rs)
    print("\n[CHECK 4/5] Verifying Rule N-04: Zero unsafe code in new runtime module...")
    runtime_mod_path = "kernel/src/userspace/runtime.rs"
    if not os.path.exists(runtime_mod_path):
        print(f"❌ FAIL: {runtime_mod_path} not found")
        sys.exit(1)
    
    with open(runtime_mod_path, "r") as f:
        for idx, line in enumerate(f, 1):
            clean_line = line.split("//")[0].strip()
            if "unsafe" in clean_line:
                print(f"❌ FAIL: Rule N-04 violation: 'unsafe' found at {runtime_mod_path}:{idx}")
                sys.exit(1)
    print(f"  ✓ {runtime_mod_path}: 0 unsafe blocks (pure safe Rust)")

    # 5. Check Architectural Separation (main.rs line count <= 190)
    print("\n[CHECK 5/5] Verifying main.rs architectural separation budget...")
    main_path = "kernel/src/main.rs"
    with open(main_path, "r") as f:
        lines = f.readlines()
    line_count = len(lines)
    if line_count > 190:
        print(f"❌ FAIL: main.rs has {line_count} lines (budget <= 190 lines)")
        sys.exit(1)
    print(f"  ✓ kernel/src/main.rs: {line_count} lines (within modularity budget <= 190 lines)")

    print("\n==================================================")
    print(" ALL SP-41 AUTONOMOUS RUNTIME CHECKS PASSED (5/5)  ")
    print("==================================================")

if __name__ == "__main__":
    verify_sp41_runtime()

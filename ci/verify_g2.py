#!/usr/bin/env python3
"""
Gate G2 Live Audit & Verification Suite (Phase 2 Core Kernel Exit).
Executes live Docker QEMU / host checks without restoring purged efe308b artifacts (DEBT-10).
"""

import hashlib
import json
import os
import subprocess
import sys
import time

REQUIRED_G2_DOCS = [
    "docs/evidence/GATE-G2-AUDIT.md",
    "docs/evidence/G2-live-revalidation.md",
    "docs/DECISIONS/gate-G2-dec001-review.md",
    "docs/DECISIONS/gate-G2-def002-review.md",
    "docs/evidence/scheduler-latency-baseline.md",
    "docs/architecture/stress-soak-spec.md",
    "docs/evidence/golden-boot-g2.log",
]


def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()


def verify_gate_g2():
    print("==================================================")
    print(" Ind OS Gate G2 Live Audit & Verification Suite   ")
    print(" Target: Gate G2 (Phase 2 Core Kernel Exit)       ")
    print("==================================================")

    print("[CHECK 1/8] Checking Gate G2 canonical docs & live pattern spec...")
    missing = [p for p in REQUIRED_G2_DOCS if not os.path.isfile(p)]
    if missing:
        for p in missing:
            print(f"  ❌ MISSING PREREQUISITE: {p}")
        sys.exit(2)
    for p in REQUIRED_G2_DOCS:
        print(f"  ✓ Found {p}")

    print("\n[CHECK 2/8] Validating DEC-001 & DEF-002 minuted decisions...")
    with open("docs/DECISIONS/gate-G2-dec001-review.md", "r", encoding="utf-8") as f:
        if "CONTINUE" not in f.read():
            print("❌ FAIL: DEC-001 review does not record CONTINUE decision")
            sys.exit(1)
    with open("docs/DECISIONS/gate-G2-def002-review.md", "r", encoding="utf-8") as f:
        if "CONFIRMED & SUNSETTED" not in f.read():
            print("❌ FAIL: DEF-002 sunset review does not confirm policy")
            sys.exit(1)
    print("  ✓ DEC-001 CONTINUE and DEF-002 sunset decision verified")

    print("\n[CHECK 3/8] Validating Rule N-01 & Syscall ABI freeze (0..11)...")
    with open("kernel/Cargo.toml", "r", encoding="utf-8") as f:
        cargo_content = f.read()
    if "[dependencies]" in cargo_content:
        dep_lines = [
            ln.strip()
            for ln in cargo_content.split("[dependencies]")[1].split("[features]")[0].splitlines()
            if ln.strip() and not ln.strip().startswith("#")
        ]
        if dep_lines:
            print(f"❌ FAIL: Rule N-01 violation in kernel/Cargo.toml: {dep_lines}")
            sys.exit(1)
    with open("kernel/src/syscall/mod.rs", "r", encoding="utf-8") as f:
        syscall_src = f.read()
    for call in [f"SYS_{name}" for name in ["YIELD", "WRITE", "EXIT", "GETPID", "SCHED_HINT", "CAP_MINT", "CAP_REVOKE", "IPC_SEND", "IPC_RECV", "IPC_CALL"]]:
        if call not in syscall_src:
            print(f"❌ FAIL: Syscall constant missing: {call}")
            sys.exit(1)
    print("  ✓ Rule N-01 clean and Syscall ABI constants present")

    print("\n[CHECK 4/8] Checking QEMU availability...")
    chk = subprocess.run(["./tools/run_qemu.sh", "--check"], capture_output=True, text=True)
    if chk.returncode != 0:
        print(f"⚠️  BLOCKED: QEMU unavailable (rc={chk.returncode})")
        sys.exit(2)
    print("  ✓ QEMU emulator ready")

    print("\n[CHECK 5/8] Auditing unsafe budget & zero ambient authority...")
    for script in ["ci/check_unsafe_budget.py", "ci/check_zero_ambient_authority.py"]:
        r = subprocess.run([sys.executable, script], capture_output=True, text=True)
        if r.returncode != 0:
            print(f"❌ FAIL: {script} exited {r.returncode}\n{r.stdout}\n{r.stderr}")
            sys.exit(1)
    print("  ✓ Unsafe budget & zero-ambient-authority checks passed")

    print("\n[CHECK 6/8] Verifying Dual-Granule architecture & QEMU (-smp 2 + mmudiag)...")
    r_dg = subprocess.run([sys.executable, "ci/verify_dual_granule_qemu.py"], capture_output=True, text=True)
    if r_dg.returncode != 0:
        print(f"❌ FAIL: verify_dual_granule_qemu.py failed:\n{r_dg.stdout}\n{r_dg.stderr}")
        sys.exit(1)
    print("  ✓ Dual-Granule QEMU gate (10/10 + SMP2 + indk-mmudiag) passed")

    print("\n[CHECK 7/8] Running live QEMU boot & comparing Phase 2 Stages 16..33...")
    os.makedirs("evidence/G2", exist_ok=True)
    boot_log_path = "evidence/G2/qemu_g2_live.log"
    boot_meta_path = "evidence/G2/qemu_g2_live.meta.json"
    r_boot = subprocess.run(
        ["./tools/run_qemu.sh", "--kernel", "kernel/target/aarch64-unknown-none/debug/indk",
         "--timeout", "8", "--log", boot_log_path, "--meta", boot_meta_path],
        capture_output=True, text=True,
    )
    if r_boot.returncode != 0:
        print(f"❌ FAIL: QEMU boot exited {r_boot.returncode}:\n{r_boot.stdout}\n{r_boot.stderr}")
        sys.exit(1)

    r_cmp = subprocess.run(
        [sys.executable, "ci/golden_log_comparator.py", boot_log_path, "docs/evidence/golden-boot-g2.log"],
        capture_output=True, text=True,
    )
    if r_cmp.returncode != 0:
        print(f"❌ FAIL: Gate G2 golden pattern comparison failed:\n{r_cmp.stdout}\n{r_cmp.stderr}")
        sys.exit(1)
    print("  ✓ Live QEMU serial matched all Gate G2 milestones (Stages 16..33)")

    print("\n[CHECK 8/8] Writing live evidence pack manifest_live.json...")
    manifest = {
        "gate": "GATE-G2",
        "phase": "Phase 2 — Core Kernel (Live Revalidation)",
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "technical_status": "PASS (LIVE QEMU VERIFIED)",
        "purged_efe308b_note": "Historical Oct-26 evidence/G2/manifest.json preserved; deleted SP-15-validation.md and golden-boot-sp15.log remain unrestored (DEBT-10).",
        "governance": {
            "audit_report_status": "RATIFIED & PASSED (docs/evidence/GATE-G2-AUDIT.md)",
            "historical_manifest_status": "PENDING_RATIFICATION in Oct-26 manifest.json"
        },
        "deliverables": {p: {"bytes": os.path.getsize(p), "sha256": hash_file(p)} for p in REQUIRED_G2_DOCS + [boot_log_path, boot_meta_path]},
    }
    with open("evidence/G2/manifest_live.json", "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=2)
    print("  ✓ Wrote evidence/G2/manifest_live.json")
    print("==================================================")
    print(" 🏆 GATE G2 LIVE VERIFICATION: PASS")
    print("==================================================")


if __name__ == "__main__":
    verify_gate_g2()

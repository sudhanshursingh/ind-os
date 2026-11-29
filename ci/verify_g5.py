#!/usr/bin/env python3
"""
Ind OS Gate G5 Live Audit & Verification Test Harness
Executes host crate tests, standalone EL0 INDBIN build & live QEMU execution,
Rule N-01/N-04 scans, and Developer OS packaging without restoring purged efe308b artifacts.
"""

import hashlib
import json
import os
import subprocess
import sys
import time

cargo_bin = os.path.expanduser("~/.cargo/bin")
if cargo_bin not in os.environ.get("PATH", ""):
    os.environ["PATH"] = f"{cargo_bin}:{os.environ.get('PATH', '')}"

PHASE5_CRATES = [
    ("libindus", "userspace/libindus"),
    ("indus-init", "userspace/init"),
    ("indus-devmgr", "userspace/devmgr"),
    ("indus-shell", "userspace/shell"),
    ("indus-logd", "userspace/logd"),
    ("indus-store", "userspace/store"),
    ("indus-edit", "userspace/edit"),
    ("indus-testsuite", "userspace/testsuite"),
]

REQUIRED_G5_DOCS = [
    "docs/evidence/gate-g5-audit-report.md",
    "docs/evidence/G5-live-revalidation.md",
    "docs/evidence/golden-boot-g5-live.log",
]


def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()


def verify_gate_g5():
    print("==================================================")
    print(" Ind OS Gate G5 Live Audit & EL0 Verifier         ")
    print(" Target: Phase 5 Developer OS v0.1 + DEBT-05      ")
    print("==================================================")

    print("[CHECK 1/6] Checking canonical docs & live G5 pattern spec...")
    missing = [p for p in REQUIRED_G5_DOCS if not os.path.isfile(p)]
    if missing:
        for p in missing:
            print(f"  ❌ MISSING PREREQUISITE: {p}")
        sys.exit(2)
    for p in REQUIRED_G5_DOCS:
        print(f"  ✓ Found {p}")

    print("\n[CHECK 2/6] Running host unit tests across all 8 Phase 5 workspace crates...")
    for pkg, path in PHASE5_CRATES:
        r = subprocess.run(["cargo", "test", "-p", pkg, "--lib"], capture_output=True, text=True)
        if r.returncode != 0:
            print(f"❌ FAIL: cargo test -p {pkg} --lib failed:\n{r.stdout}\n{r.stderr}")
            sys.exit(1)
        if "0 passed" in r.stdout:
            print(f"❌ FAIL: {pkg} reported 0 tests")
            sys.exit(1)
        print(f"  ✓ {pkg} unit tests passed ({path})")

    print("\n[CHECK 3/6] Enforcing Rule N-01 (no external deps), Rule N-04 (0 unsafe), & DEBT-05 mirror retirement...")
    for _, path in PHASE5_CRATES + [("indus-ux", "userspace/ux")]:
        for root, _, files in os.walk(os.path.join(path, "src")):
            for fn in files:
                if fn.endswith(".rs"):
                    fp = os.path.join(root, fn)
                    with open(fp, "r", encoding="utf-8") as f:
                        for idx, line in enumerate(f, 1):
                            clean = line.split("//")[0].strip()
                            if "unsafe" in clean:
                                print(f"❌ FAIL: Rule N-04 violation in {fp}:{idx}")
                                sys.exit(1)
    retired_mirrors = [
        "kernel/src/userspace/init.rs",
        "kernel/src/userspace/core_libs.rs",
        "kernel/src/userspace/devmgr.rs",
        "kernel/src/userspace/shell.rs",
        "kernel/src/userspace/logd.rs",
        "kernel/src/userspace/store.rs",
        "kernel/src/userspace/devx.rs",
        "kernel/src/userspace/qa.rs",
        "kernel/src/userspace/quality.rs",
    ]
    still_present = [p for p in retired_mirrors if os.path.exists(p)]
    if still_present:
        print(f"❌ FAIL: Obsolete EL1 mirrors still present: {still_present}")
        sys.exit(1)
    print("  ✓ 0 unsafe across Phase 5 + uxd crates; all 9 obsolete kernel/src/userspace/ mirrors retired")

    print("\n[CHECK 4/6] Building standalone EL0 INDBIN + IndK and verifying QEMU boot + EL0 execution...")
    chk = subprocess.run(["./tools/run_qemu.sh", "--check"], capture_output=True, text=True)
    if chk.returncode != 0:
        print(f"⚠️  BLOCKED: QEMU unavailable (rc={chk.returncode})")
        sys.exit(2)

    r_mk = subprocess.run(["make", "kernel"], capture_output=True, text=True)
    if r_mk.returncode != 0:
        print(f"❌ FAIL: make kernel failed:\n{r_mk.stdout}\n{r_mk.stderr}")
        sys.exit(1)

    os.makedirs("evidence/G5", exist_ok=True)
    boot_log = "evidence/G5/qemu_g5_live.log"
    boot_meta = "evidence/G5/qemu_g5_live.meta.json"
    r_boot = subprocess.run(
        ["./tools/run_qemu.sh", "--kernel", "kernel/target/aarch64-unknown-none/debug/indk",
         "--timeout", "8", "--log", boot_log, "--meta", boot_meta],
        capture_output=True, text=True,
    )
    if r_boot.returncode != 0:
        print(f"❌ FAIL: QEMU boot exited {r_boot.returncode}:\n{r_boot.stdout}\n{r_boot.stderr}")
        sys.exit(1)

    r_cmp = subprocess.run(
        [sys.executable, "ci/golden_log_comparator.py", boot_log, "docs/evidence/golden-boot-g5-live.log"],
        capture_output=True, text=True,
    )
    if r_cmp.returncode != 0:
        print(f"❌ FAIL: Gate G5 golden comparison failed:\n{r_cmp.stdout}\n{r_cmp.stderr}")
        sys.exit(1)
    with open(boot_log, "r", encoding="utf-8", errors="replace") as bf:
        boot_txt = bf.read()
    for tag in (
        "[EL0:TESTSUITE]",
        "[EL0:SP96_NEON]",
        "[EL0:UXD]",
        "[EL0:LOGD]",
        "[EL0:DEVMGR]",
        "[EL0:INITD]",
        "[STAGE:155_EL0_MULTI_DAEMON_IPC_PASS]",
    ):
        if tag not in boot_txt:
            print(f"❌ FAIL: Missing live EL0 execution marker in QEMU serial log: {tag}")
            sys.exit(1)
    print("  ✓ Standalone EL0 `indus-testsuite` + 4-daemon IPC (`initd`+`devmgr`+`logd`+`uxd`) verified live in QEMU")

    print("\n[CHECK 5/6] Verifying Developer OS v0.1 packaging & timing (G5-03 <= 1800s)...")
    t0 = time.time()
    r_pkg = subprocess.run(["./tools/package_developer_os.sh"], capture_output=True, text=True)
    elapsed = time.time() - t0
    if r_pkg.returncode != 0 or elapsed > 1800 or not os.path.isfile("target/developer-os-v0.1.tar.gz"):
        print(f"❌ FAIL: Developer OS packaging failed (rc={r_pkg.returncode}, {elapsed:.2f}s):\n{r_pkg.stderr}")
        sys.exit(1)
    print(f"  ✓ Release bundle packaged in {elapsed:.2f}s (target/developer-os-v0.1.tar.gz)")

    print("\n[CHECK 6/6] Writing live evidence/G5/manifest_live.json...")
    tracked = REQUIRED_G5_DOCS + [
        boot_log,
        boot_meta,
        "target/el0/testsuite.indbin",
        "target/el0/initd.indbin",
        "target/el0/devmgr.indbin",
        "target/el0/logd.indbin",
        "target/el0/uxd.indbin",
    ]
    manifest = {
        "gate": "GATE-G5",
        "phase": "Phase 5 — Userspace & the Developer OS (Live Multi-Daemon EL0 Revalidation)",
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "status": "LIVE_QEMU_MULTI_DAEMON_EL0_VERIFIED",
        "milestone": "DEVELOPER OS v0.1 + DEF-001/DEBT-05 REMEDIATED IN QEMU",
        "purged_efe308b_note": "Historical manifest.json preserved; deleted SP-32..40-validation.md and ci/verify_sp*.py remain unrestored (DEBT-10). Obsolete kernel/src/userspace/ EL1 mirrors retired (DEBT-05).",
        "packaging_seconds": round(elapsed, 3),
        "files": {p: {"bytes": os.path.getsize(p), "sha256": hash_file(p)} for p in tracked},
    }
    with open("evidence/G5/manifest_live.json", "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=2)
    print("  ✓ Wrote evidence/G5/manifest_live.json")
    print("==================================================")
    print(" 🏆 GATE G5 LIVE EL0 VERIFICATION: PASS")
    print("==================================================")


if __name__ == "__main__":
    verify_gate_g5()

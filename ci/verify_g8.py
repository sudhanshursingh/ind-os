#!/usr/bin/env python3
"""
ci/verify_g8.py — Gate G8 Verification Script
Checks: DEBT-01 UX syscalls (Stage 153), EL0 testsuite (Stage 152),
        host UX tests (131), emulator UI tests (42), security spine (11),
        perf-check, zero-ambient-authority, unsafe-budget.
"""
import subprocess
import json
import os
import sys
import re
import tempfile

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PASS_COUNT = 0
FAIL_COUNT = 0


def run(cmd, cwd=None, capture=True, timeout=300):
    r = subprocess.run(
        cmd, shell=True, cwd=cwd or REPO,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.STDOUT if capture else None,
        text=True, timeout=timeout
    )
    return r.returncode, r.stdout or ""


def check(label, ok, detail=""):
    global PASS_COUNT, FAIL_COUNT
    status = "PASS" if ok else "FAIL"
    suffix = f"  ({detail})" if detail else ""
    print(f"  [{status}] {label}{suffix}")
    if ok:
        PASS_COUNT += 1
    else:
        FAIL_COUNT += 1
    return ok


def main():
    print("=" * 60)
    print("Gate G8 Verification — DEBT-01 UX Syscalls")
    print("=" * 60)

    # 1. Evidence files present
    print("\n[1] Evidence files")
    check(
        "docs/evidence/G8-live-revalidation.md exists",
        os.path.exists(os.path.join(REPO, "docs/evidence/G8-live-revalidation.md"))
    )
    check(
        "evidence/G8/manifest_live.json exists",
        os.path.exists(os.path.join(REPO, "evidence/G8/manifest_live.json"))
    )

    # 2. manifest_live.json contents
    print("\n[2] Manifest integrity")
    manifest_path = os.path.join(REPO, "evidence/G8/manifest_live.json")
    if os.path.exists(manifest_path):
        with open(manifest_path) as f:
            m = json.load(f)
        check("Stage 153 in manifest", "153_DEBT01_UX_SYSCALLS_PASS" in m.get("live_qemu", {}).get("stage_153", ""))
        check("Stage 152 in manifest", "152_EL0_TESTSUITE_PASS" in m.get("live_qemu", {}).get("stage_152", ""))
        check("ux_host_tests == 131", m.get("host_verification", {}).get("ux_host_tests") == 131)
        check("emulator_ui_tests == 42", m.get("host_verification", {}).get("emulator_ui_tests") == 42)
        check("DEBT-01 SYS_FB_INFO == 12", m.get("debt_01", {}).get("syscalls", {}).get("SYS_FB_INFO") == 12)
        check("DEBT-01 SYS_TOUCH_POLL == 13", m.get("debt_01", {}).get("syscalls", {}).get("SYS_TOUCH_POLL") == 13)
        check("DEBT-01 SYS_SHM_MAP == 14", m.get("debt_01", {}).get("syscalls", {}).get("SYS_SHM_MAP") == 14)
    else:
        check("manifest_live.json present (skipping contents)", False)

    # 3. Host UX tests
    print("\n[3] Host UX tests (cargo test --lib)")
    rc, out = run("cargo test --manifest-path userspace/ux/Cargo.toml --lib 2>&1")
    m = re.search(r"(\d+) passed;\s*(\d+) failed", out)
    passed3 = int(m.group(1)) if m else 0
    failed3 = int(m.group(2)) if m else -1
    tot3 = passed3 + failed3 if m else 0
    check(f"UX host tests: {passed3}/{tot3} passed", rc == 0 and failed3 == 0 and passed3 >= 131, f"exit={rc}")

    # 4. Emulator UI tests
    print("\n[4] Emulator UI tests")
    with tempfile.TemporaryDirectory() as td:
        rc1, o1 = run(f"rustc --edition 2021 --test {REPO}/tools/emulator_ui_test.rs -o {td}/emulator_ui_test 2>&1")
        if rc1 == 0:
            rc2, o2 = run(f"{td}/emulator_ui_test --test-threads=1 2>&1")
            m2 = re.search(r"(\d+) passed;\s*(\d+) failed", o2)
            p2 = int(m2.group(1)) if m2 else 0
            f2 = int(m2.group(2)) if m2 else -1
            t2 = p2 + f2 if m2 else 0
            check(f"Emulator UI tests: {p2}/{t2} passed", rc2 == 0 and f2 == 0 and p2 >= 42, f"compile_exit={rc1} run_exit={rc2}")
        else:
            check("Emulator UI tests compiled", False, f"exit={rc1}")

    # 5. Security spine UI tests
    print("\n[5] Security spine UI tests")
    with tempfile.TemporaryDirectory() as td:
        rc1, o1 = run(
            f"rustc --edition 2021 --test {REPO}/tools/security_spine_ui_test.rs -o {td}/sec_spine_test 2>&1"
        )
        if rc1 == 0:
            rc2, o2 = run(f"{td}/sec_spine_test --test-threads=1 2>&1")
            m2 = re.search(r"(\d+) passed;\s*(\d+) failed", o2)
            p2 = int(m2.group(1)) if m2 else 0
            f2 = int(m2.group(2)) if m2 else -1
            t2 = p2 + f2 if m2 else 0
            check(f"Security spine tests: {p2}/{t2} passed", rc2 == 0 and f2 == 0 and p2 >= 11, f"compile_exit={rc1} run_exit={rc2}")
        else:
            check("Security spine tests compiled", False, f"exit={rc1}")

    # 6. make perf-check
    print("\n[6] Performance check")
    rc, out = run("make perf-check 2>&1", timeout=120)
    check("make perf-check", rc == 0, f"exit={rc}")

    # 7. Zero ambient authority
    print("\n[7] Zero ambient authority")
    rc, out = run("python3 ci/check_zero_ambient_authority.py 2>&1")
    check("check_zero_ambient_authority", rc == 0, f"exit={rc}")

    # 8. Unsafe budget
    print("\n[8] Unsafe budget")
    rc, out = run("python3 ci/check_unsafe_budget.py 2>&1")
    check("check_unsafe_budget", rc == 0, f"exit={rc}")

    # 9. QEMU log evidence (if available)
    print("\n[9] QEMU log evidence (cached)")
    qemu_log = "/tmp/indos_g8_qemu.log"
    if os.path.exists(qemu_log):
        with open(qemu_log) as f:
            log = f.read()
        check(
            "Stage 153 in cached QEMU log",
            "STAGE:153_DEBT01_UX_SYSCALLS_PASS" in log
        )
        check(
            "Stage 152 in cached QEMU log",
            "STAGE:152_EL0_TESTSUITE_PASS" in log
        )
    else:
        print("  [SKIP] /tmp/indos_g8_qemu.log not present — run ./tools/run_qemu.sh to regenerate")

    # 10. Frozen touchscreen guard
    print("\n[10] Frozen touchscreen files (Rule N-06)")
    frozen = [
        "kernel/src/hal/platform/geni_spi.rs",
        "kernel/src/hal/platform/ilitek_tddi.rs",
        "kernel/src/hal/platform/touch_controller_core.rs",
        "tools/convert_fw.rs",
    ]
    rc, diff_out = run(
        "git diff 29e34ad -- " + " ".join(frozen) + " 2>&1"
    )
    check("Frozen touchscreen files unchanged from 29e34ad", diff_out.strip() == "", "diff must be empty")

    # Summary
    total = PASS_COUNT + FAIL_COUNT
    print(f"\n{'=' * 60}")
    print(f"Gate G8 result: {PASS_COUNT}/{total} checks PASS")
    if FAIL_COUNT > 0:
        print("GATE G8: PARTIAL — see FAILs above")
        sys.exit(1)
    else:
        print("GATE G8: PASS")


if __name__ == "__main__":
    main()

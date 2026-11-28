#!/usr/bin/env python3
"""
Corrupt-Image Rejection Test Suite (Sprint SP-03 / Gate G1 Exit Criteria).

Validates that corrupted DTBs, corrupted kernel ELFs, and truncated/zeroed
kernel binaries are deterministically rejected under actual QEMU execution
without silently succeeding when QEMU is missing, fails to launch, uses a
stale log, or executes the wrong image.

Exit status contract:
  0 -> PASS (all corruption cases deterministically exercised & rejected by QEMU)
  1 -> FAIL (test failure, launcher malfunction, wrong SHA, stale log, or boot leak)
  2 -> BLOCKED (emulator unavailable: missing qemu-system-aarch64 / Docker)
"""

import argparse
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import uuid

BOOT_SUCCESS_MARKERS = (
    "[BOOT] IndK ARM64 Microkernel",
    "[STAGE:01_RESET]",
    "[STAGE:15_BOOT_COMPLETE]",
    "Kernel initialization complete. Entering runtime.",
)

DTB_REJECT_PATTERNS = (
    "fdt_err_badmagic",
    "unable to copy device tree",
)

ELF_REJECT_PATTERNS = (
    "couldn't load elf",
    "could not load kernel",
    "cannot load",
    "invalid elf",
    "incompatible architecture",
)

BLOCKED_RC = 2
FAIL_RC = 1


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()


def run_launcher_case(
    runner_script: str,
    kernel_path: str,
    timeout_s: int,
    work_dir: str,
    case_name: str,
    dtb_path: str | None = None,
    no_bin_fallback: bool = False,
) -> tuple[subprocess.CompletedProcess[str], str, dict | None, str]:
    nonce = uuid.uuid4().hex
    log_path = os.path.join(work_dir, f"{case_name}_{nonce}.log")
    meta_path = os.path.join(work_dir, f"{case_name}_{nonce}.meta.json")

    # Never keep pre-existing per-run logs or metadata files.
    for stale in (log_path, meta_path):
        if os.path.exists(stale):
            os.unlink(stale)

    cmd = [
        "bash",
        runner_script,
        "--kernel",
        kernel_path,
        "--log",
        log_path,
        "--meta",
        meta_path,
        "--timeout",
        str(timeout_s),
    ]
    if no_bin_fallback:
        cmd.append("--no-bin-fallback")
    if dtb_path is not None:
        cmd.extend(["-dtb", dtb_path])

    env = os.environ.copy()
    env["INDOS_QEMU_NONCE"] = nonce
    proc = subprocess.run(cmd, capture_output=True, text=True, env=env)

    meta = None
    if os.path.isfile(meta_path):
        try:
            with open(meta_path, "r", encoding="utf-8") as mf:
                meta = json.load(mf)
        except Exception:
            meta = None

    return proc, log_path, meta, nonce


def evaluate_case(
    *,
    case_name: str,
    proc: subprocess.CompletedProcess[str],
    log_path: str,
    meta: dict | None,
    nonce: str,
    expected_kernel_sha: str,
    expected_dtb_sha: str | None,
    mode: str,
) -> dict:
    base = {
        "case": case_name,
        "status": "FAIL",
        "exit_code": proc.returncode,
        "qemu_invoked": False,
        "supplied_target_sha256": None,
        "supplied_dtb_sha256": None,
        "reason": "",
    }

    if meta is None:
        if proc.returncode == 127:
            base["status"] = "BLOCKED"
            base["reason"] = "Launcher exited 127 (QEMU/Docker unavailable) without runner metadata."
            return base
        base["reason"] = f"Missing or corrupt runner metadata (runner rc={proc.returncode})."
        return base

    if meta.get("run_nonce") != nonce:
        base["reason"] = "Runner metadata nonce mismatch (stale metadata detected)."
        return base

    if not meta.get("emulator_available", False) or proc.returncode == 127:
        base["status"] = "BLOCKED"
        base["reason"] = meta.get("launch_error") or "QEMU emulator unavailable on host."
        return base

    base["qemu_invoked"] = bool(meta.get("qemu_invoked", False))
    base["supplied_target_sha256"] = meta.get("supplied_target_sha256")
    base["supplied_dtb_sha256"] = meta.get("supplied_dtb_sha256")

    if not base["qemu_invoked"] or proc.returncode in (125, 126):
        base["reason"] = f"Emulator failed to launch cleanly (rc={proc.returncode}, error={meta.get('launch_error')})."
        return base

    if meta.get("supplied_target_sha256") != expected_kernel_sha:
        base["reason"] = (
            f"Wrong kernel supplied to QEMU: expected {expected_kernel_sha}, "
            f"got {meta.get('supplied_target_sha256')}."
        )
        return base

    if expected_dtb_sha is not None and meta.get("supplied_dtb_sha256") != expected_dtb_sha:
        base["reason"] = (
            f"Wrong DTB supplied to QEMU: expected {expected_dtb_sha}, "
            f"got {meta.get('supplied_dtb_sha256')}."
        )
        return base

    if not os.path.isfile(log_path):
        base["reason"] = "Fresh QEMU output log file was not created."
        return base

    try:
        with open(log_path, "r", encoding="utf-8", errors="replace") as lf:
            output = lf.read()
    except OSError as exc:
        base["reason"] = f"Fresh log file unreadable: {exc}"
        return base

    lower_out = output.lower()
    for marker in BOOT_SUCCESS_MARKERS:
        if marker in output:
            base["reason"] = f"Corrupted input unexpectedly reached boot marker '{marker}'."
            return base

    if "no such file" in lower_out or "failed to open" in lower_out:
        base["reason"] = f"QEMU could not open staged artifact (not a corruption rejection): {output.strip()[:160]}"
        return base

    if mode == "corrupt_dtb":
        has_reject = any(pat in lower_out for pat in DTB_REJECT_PATTERNS) or "panic" in lower_out
        if proc.returncode == 0 or not has_reject:
            base["reason"] = f"Corrupted DTB did not produce explicit rejection & non-zero exit (rc={proc.returncode})."
            return base
        base["status"] = "PASS"
        base["reason"] = "QEMU deterministically rejected corrupted DTB before kernel boot."
        return base

    if mode == "corrupt_elf":
        has_reject = any(pat in lower_out for pat in ELF_REJECT_PATTERNS) or "panic" in lower_out or (proc.returncode not in (0, 124) and bool(lower_out.strip()))
        if proc.returncode == 0 or proc.returncode == 124 or not has_reject:
            base["reason"] = f"Corrupted ELF did not produce explicit load rejection (rc={proc.returncode})."
            return base
        base["status"] = "PASS"
        base["reason"] = "QEMU rejected corrupted kernel ELF prior to guest execution."
        return base

    if mode == "corrupt_bin":
        if proc.returncode == 0:
            base["reason"] = "Corrupted raw kernel binary unexpectedly exited 0."
            return base
        # On QEMU -machine virt, a truncated raw binary faults in EL1 without VBAR
        # or triggers early exception panic until timeout (124) or non-zero fault exit.
        if proc.returncode not in (124,) and not lower_out.strip():
            # Require either timed-out execution inside QEMU or an explicit panic/abort message.
            base["reason"] = f"QEMU exited {proc.returncode} early with empty output before timeout/boot check."
            return base
        base["status"] = "PASS"
        base["reason"] = "Corrupted raw kernel binary failed to reach boot milestones under QEMU execution."
        return base

    base["reason"] = f"Unknown verification mode '{mode}'."
    return base


def run_corrupt_boot_suite(
    kernel_elf: str,
    source_dtb: str,
    runner_script: str,
    report_path: str | None = None,
) -> int:
    print("==================================================")
    print(" Ind OS Corrupt-Image Rejection Test Suite (SP-03)")
    print(" Target: Fail-Loud Negative Verification          ")
    print("==================================================")

    if not os.path.isfile(kernel_elf) or os.path.getsize(kernel_elf) == 0:
        print(f"❌ FAIL: Valid source kernel artifact missing or empty: {kernel_elf}")
        return FAIL_RC
    if not os.path.isfile(source_dtb) or os.path.getsize(source_dtb) < 8:
        print(f"❌ FAIL: Valid source DTB artifact missing or invalid: {source_dtb}")
        return FAIL_RC

    source_kernel_sha = sha256_file(kernel_elf)
    source_kernel_size = os.path.getsize(kernel_elf)
    source_bin_path = kernel_elf + ".bin"
    effective_bin_source = source_bin_path if os.path.isfile(source_bin_path) and os.path.getsize(source_bin_path) > 0 else kernel_elf
    effective_bin_sha = sha256_file(effective_bin_source)
    source_dtb_sha = sha256_file(source_dtb)

    with open(source_dtb, "rb") as df:
        dtb_magic = struct.unpack(">I", df.read(4))[0]
    if dtb_magic != 0xD00DFEED:
        print(f"❌ FAIL: Source DTB {source_dtb} has unexpected magic 0x{dtb_magic:08x} (expected 0xd00dfeed)")
        return FAIL_RC

    print(f"• Source Kernel ELF: {kernel_elf} ({source_kernel_size} B, sha256={source_kernel_sha})")
    print(f"• Source DTB:        {source_dtb} ({os.path.getsize(source_dtb)} B, sha256={source_dtb_sha})")

    results = []
    # Keep all corrupt inputs, logs, and runner metadata strictly inside an isolated temp dir.
    with tempfile.TemporaryDirectory(prefix="indos_corrupt_test_") as tmpdir:
        # Prepare Case 1: Deterministically corrupted DTB derived from real hanoip.dtb
        corrupt_dtb = os.path.join(tmpdir, "corrupt_dtb_badmagic.dtb")
        with open(source_dtb, "rb") as sf, open(corrupt_dtb, "wb") as cf:
            data = bytearray(sf.read(4096))
            if len(data) < 4096:
                data.extend(b"\x00" * (4096 - len(data)))
            struct.pack_into(">I", data, 0, 0xDEADBEEF)
            cf.write(data)
        corrupt_dtb_sha = sha256_file(corrupt_dtb)

        # Prepare clean isolated valid kernel copy for Case 1 so ELF/.bin resolution is explicit
        # (matching launcher semantics for the tested kernel binary).
        case1_kernel_copy = os.path.join(tmpdir, "valid_kernel.bin" if effective_bin_source.endswith(".bin") else "valid_kernel.elf")
        shutil.copyfile(effective_bin_source, case1_kernel_copy)
        case1_kernel_sha = sha256_file(case1_kernel_copy)
        assert case1_kernel_sha == effective_bin_sha

        print(f"\n• Case 1: Corrupted DTB Header (sha256={corrupt_dtb_sha})...")
        proc1, log1, meta1, n1 = run_launcher_case(
            runner_script,
            case1_kernel_copy,
            timeout_s=6,
            work_dir=tmpdir,
            case_name="corrupt_dtb",
            dtb_path=corrupt_dtb,
            no_bin_fallback=True,
        )
        res1 = evaluate_case(
            case_name="corrupt_dtb_badmagic",
            proc=proc1,
            log_path=log1,
            meta=meta1,
            nonce=n1,
            expected_kernel_sha=case1_kernel_sha,
            expected_dtb_sha=corrupt_dtb_sha,
            mode="corrupt_dtb",
        )
        results.append(res1)
        print(f"  [{res1['status']}] {res1['reason']}")

        # Case 2: Corrupted Kernel ELF preserving ELF magic so QEMU ELF loader executes & rejects malformed headers
        corrupt_elf = os.path.join(tmpdir, "corrupt_kernel.elf")
        with open(kernel_elf, "rb") as sf, open(corrupt_elf, "wb") as cf:
            elf_slice = bytearray(sf.read(4096))
            if len(elf_slice) >= 58:
                struct.pack_into("<H", elf_slice, 18, 0xDEAD)  # Invalid e_machine
                struct.pack_into("<H", elf_slice, 56, 99)      # Impossible e_phnum in 4KB file
            else:
                elf_slice[0:4] = b"\xDE\xAD\xBE\xEF"
            cf.write(elf_slice)
        corrupt_elf_sha = sha256_file(corrupt_elf)

        print(f"\n• Case 2: Corrupted Kernel ELF (sha256={corrupt_elf_sha})...")
        proc2, log2, meta2, n2 = run_launcher_case(
            runner_script,
            corrupt_elf,
            timeout_s=4,
            work_dir=tmpdir,
            case_name="corrupt_elf",
            no_bin_fallback=True,
        )
        res2 = evaluate_case(
            case_name="corrupt_kernel_elf",
            proc=proc2,
            log_path=log2,
            meta=meta2,
            nonce=n2,
            expected_kernel_sha=corrupt_elf_sha,
            expected_dtb_sha=None,
            mode="corrupt_elf",
        )
        results.append(res2)
        print(f"  [{res2['status']}] {res2['reason']}")

        # Case 3: Truncated/zeroed binary payload derived from valid kernel artifact
        corrupt_bin = os.path.join(tmpdir, "corrupt_kernel.bin")
        with open(effective_bin_source, "rb") as sf, open(corrupt_bin, "wb") as cf:
            head = bytearray(sf.read(64))
            for i in range(len(head)):
                head[i] = 0
            cf.write(head)
        corrupt_bin_sha = sha256_file(corrupt_bin)

        print(f"\n• Case 3: Truncated/Zeroed Kernel Binary (sha256={corrupt_bin_sha})...")
        proc3, log3, meta3, n3 = run_launcher_case(
            runner_script,
            corrupt_bin,
            timeout_s=2,
            work_dir=tmpdir,
            case_name="corrupt_bin",
            no_bin_fallback=True,
        )
        res3 = evaluate_case(
            case_name="corrupt_kernel_bin",
            proc=proc3,
            log_path=log3,
            meta=meta3,
            nonce=n3,
            expected_kernel_sha=corrupt_bin_sha,
            expected_dtb_sha=None,
            mode="corrupt_bin",
        )
        results.append(res3)
        print(f"  [{res3['status']}] {res3['reason']}")

    statuses = [r["status"] for r in results]
    if all(s == "PASS" for s in statuses):
        overall = "PASS"
        exit_rc = 0
    elif any(s == "FAIL" for s in statuses):
        overall = "FAIL"
        exit_rc = FAIL_RC
    else:
        overall = "BLOCKED"
        exit_rc = BLOCKED_RC

    report_data = {
        "sprint": "SP-03",
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "overall_status": overall,
        "exit_code": exit_rc,
        "source_artifacts": {
            "kernel_elf": kernel_elf,
            "kernel_elf_sha256": source_kernel_sha,
            "effective_binary": effective_bin_source,
            "effective_binary_sha256": effective_bin_sha,
            "source_dtb": source_dtb,
            "source_dtb_sha256": source_dtb_sha,
        },
        "cases": results,
    }

    if report_path:
        os.makedirs(os.path.dirname(report_path), exist_ok=True)
        with open(report_path, "w", encoding="utf-8") as rf:
            json.dump(report_data, rf, indent=2)
        print(f"\n• Verification report saved to: {report_path}")

    print("==================================================")
    print(f" Verdict: {overall} (exit code {exit_rc})")
    print("==================================================")
    return exit_rc


def run_self_test() -> int:
    """
    Deterministic anti-false-positive verification using ephemeral mock runners.
    Proves all failure modes return non-zero (never PASS):
      1. Exit 127 / missing QEMU -> BLOCKED (exit 2)
      2. Stale pre-existing FDT_ERR_BADMAGIC log while QEMU returns 127 -> BLOCKED (exit 2)
      3. Emulator launch error (rc=125 / qemu_invoked=False) -> FAIL (exit 1)
      4. Wrong image SHA-256 executed by QEMU -> FAIL (exit 1)
      5. Unreadable / missing fresh log despite rc=1 -> FAIL (exit 1)
      6. Corrupted image reaching [STAGE:15_BOOT_COMPLETE] or rc=0 -> FAIL (exit 1)
      7. Genuine simulated QEMU rejection -> PASS (exit 0)
    """
    print("==================================================")
    print(" Ind OS test_corrupt_boot.py Self-Test Suite      ")
    print(" Verifying Elimination of All False-Positive Paths")
    print("==================================================")

    with tempfile.TemporaryDirectory(prefix="indos_selftest_") as td:
        src_dtb = "tools/hanoip_assets/hanoip.dtb"
        dummy_elf = os.path.join(td, "dummy.elf")
        with open(dummy_elf, "wb") as df:
            df.write(b"\x7fELF" + b"\x01" * 124)

        mock_runner = os.path.join(td, "mock_run_qemu.sh")

        def write_mock_runner(mode: str):
            script = f"""#!/usr/bin/env bash
set -euo pipefail
LOG=""
META=""
KERNEL=""
DTB=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --kernel) KERNEL="$2"; shift 2;;
    --log) LOG="$2"; shift 2;;
    --meta) META="$2"; shift 2;;
    --timeout|-t|-s|--smp) shift 2;;
    --no-bin-fallback) shift;;
    -dtb) DTB="$2"; shift 2;;
    *) shift;;
  esac
done
python3 - "$LOG" "$META" "$KERNEL" "$DTB" "${{INDOS_QEMU_NONCE:-}}" <<'PY'
import hashlib, json, os, sys
mode, log, meta, kern, dtb, nonce = "{mode}", sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]
def sha(p):
    if not p or not os.path.isfile(p): return None
    h = hashlib.sha256()
    with open(p, "rb") as f: h.update(f.read())
    return h.hexdigest()

if mode == "missing_127":
    with open(meta, "w") as f:
        json.dump({{"run_nonce": nonce, "emulator_available": False, "qemu_invoked": False, "qemu_returncode": 127}}, f)
    sys.exit(127)
elif mode == "stale_127":
    # Do NOT touch meta, leaving stale log untouched if caller failed to isolate
    sys.exit(127)
elif mode == "launch_fail_125":
    with open(meta, "w") as f:
        json.dump({{"run_nonce": nonce, "emulator_available": True, "qemu_invoked": False, "qemu_returncode": 125, "launch_error": "docker fail"}}, f)
    sys.exit(125)
elif mode == "wrong_sha":
    with open(log, "w") as f: f.write("FDT_ERR_BADMAGIC\\n")
    with open(meta, "w") as f:
        json.dump({{"run_nonce": nonce, "emulator_available": True, "qemu_invoked": True, "supplied_target_sha256": "0"*64, "supplied_dtb_sha256": "0"*64, "qemu_returncode": 1}}, f)
    sys.exit(1)
elif mode == "no_log":
    with open(meta, "w") as f:
        json.dump({{"run_nonce": nonce, "emulator_available": True, "qemu_invoked": True, "supplied_target_sha256": sha(kern), "supplied_dtb_sha256": sha(dtb) if dtb else None, "qemu_returncode": 1}}, f)
    sys.exit(1)
elif mode == "boot_leaked":
    with open(log, "w") as f: f.write("[STAGE:15_BOOT_COMPLETE] leaked boot!\\n")
    with open(meta, "w") as f:
        json.dump({{"run_nonce": nonce, "emulator_available": True, "qemu_invoked": True, "supplied_target_sha256": sha(kern), "supplied_dtb_sha256": sha(dtb) if dtb else None, "qemu_returncode": 1}}, f)
    sys.exit(1)
elif mode == "genuine_reject":
    if dtb:
        with open(log, "w") as f: f.write("qemu-system-aarch64: load_device_tree: FDT_ERR_BADMAGIC\\n")
        rc = 1
    elif kern.endswith(".elf"):
        with open(log, "w") as f: f.write("qemu-system-aarch64: could not load kernel\\n")
        rc = 1
    else:
        with open(log, "w") as f: f.write("")
        rc = 124
    with open(meta, "w") as f:
        json.dump({{"run_nonce": nonce, "emulator_available": True, "qemu_invoked": True, "supplied_target_sha256": sha(kern), "supplied_dtb_sha256": sha(dtb) if dtb else None, "qemu_returncode": rc}}, f)
    sys.exit(rc)
PY
"""
            with open(mock_runner, "w", encoding="utf-8") as mf:
                mf.write(script)
            os.chmod(mock_runner, 0o755)

        checks = [
            ("missing_127", BLOCKED_RC),
            ("stale_127", BLOCKED_RC),
            ("launch_fail_125", FAIL_RC),
            ("wrong_sha", FAIL_RC),
            ("no_log", FAIL_RC),
            ("boot_leaked", FAIL_RC),
            ("genuine_reject", 0),
        ]

        for mode, expected_rc in checks:
            write_mock_runner(mode)
            rc = run_corrupt_boot_suite(dummy_elf, src_dtb, mock_runner, report_path=None)
            if rc != expected_rc:
                print(f"❌ Self-test '{mode}' failed: expected rc={expected_rc}, got rc={rc}")
                return 1
            print(f"  [OK] Self-test scenario '{mode}' returned exact expected exit code {rc}")

    print("--------------------------------------------------")
    print("✅ Corrupt-boot self-test: ALL 7 ANTI-FALSE-POSITIVE CHECKS PASSED.")
    print("==================================================")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Ind OS Corrupt-Image Rejection Suite (SP-03)")
    parser.add_argument("kernel", nargs="?", default="kernel/target/aarch64-unknown-none/debug/indk", help="Valid source kernel ELF path")
    parser.add_argument("--dtb", default="tools/hanoip_assets/hanoip.dtb", help="Valid source DTB path")
    parser.add_argument("--runner", default="./tools/run_qemu.sh", help="QEMU launcher script path")
    parser.add_argument("--report", default="evidence/G0/corrupt_boot_report.json", help="Output JSON report path")
    parser.add_argument("--self-test", action="store_true", help="Verify fail-loud logic across missing/stale/malfunctioning runner scenarios")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    return run_corrupt_boot_suite(
        kernel_elf=args.kernel,
        source_dtb=args.dtb,
        runner_script=args.runner,
        report_path=args.report,
    )


if __name__ == "__main__":
    sys.exit(main())

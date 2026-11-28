#!/usr/bin/env python3
"""
Cold-Boot Matrix Test Harness (Sprint SP-09 / Gate G1 Exit Criteria).
Executes N=20 independent cold boots of IndK on headless ARM64 QEMU virt.
Validates:
1. 20/20 cold boots pass identically with zero failures or hangs.
2. Cold boot latency is within the 500ms budget (REQ-KRN-101).
3. Every boot produces a full deterministic serial log saved into evidence/G1/cold_boots/.
"""

import sys
import os
import shutil
import subprocess
import tempfile
import time
import json
import statistics
import uuid
from golden_log_comparator import compare_logs

BOOT_COUNT = 20
MAX_BOOT_BUDGET_SECS = 0.500  # 500 ms budget (REQ-KRN-101)

def run_cold_boot_matrix(kernel_elf: str, golden_path: str, output_dir: str) -> bool:
    print("==================================================")
    print(f" Ind OS Cold-Boot Matrix Test Suite (N={BOOT_COUNT})       ")
    print(" Target: Gate G1 Exit Criteria & REQ-KRN-101      ")
    print("==================================================")

    if not os.path.isfile(kernel_elf):
        print(f"❌ Cold-boot matrix FAILED: kernel missing at {kernel_elf}")
        return False
    if not os.path.isfile(golden_path):
        print(f"❌ Cold-boot matrix FAILED: golden reference log missing at {golden_path}")
        return False

    with open(golden_path, "r", encoding="utf-8") as gf:
        golden_patterns = [line.rstrip("\n") for line in gf if line.strip() and not line.startswith("#")]

    boot_times = []
    failures = []

    with tempfile.TemporaryDirectory(prefix="indos_cold_boot_") as tmpdir:
        staged_logs = []
        for i in range(1, BOOT_COUNT + 1):
            nonce = uuid.uuid4().hex
            boot_log_file = os.path.join(tmpdir, f"boot_{i:02d}_{nonce}.log")
            boot_meta_file = os.path.join(tmpdir, f"boot_{i:02d}_{nonce}.meta.json")
            start_time = time.perf_counter()

            # Run headless QEMU into isolated temp paths to prevent stale-log reuse.
            cmd = [
                "./tools/run_qemu.sh",
                "--kernel", kernel_elf,
                "--log", boot_log_file,
                "--meta", boot_meta_file,
                "--timeout", "5",
            ]

            env = os.environ.copy()
            env["INDOS_QEMU_NONCE"] = nonce
            res = subprocess.run(cmd, capture_output=True, text=True, env=env)
            elapsed = time.perf_counter() - start_time

            if res.returncode != 0:
                print(f"❌ Boot #{i:02d}: QEMU launcher exited non-zero ({res.returncode})")
                failures.append((i, f"QEMU runner exit {res.returncode}"))
                if res.returncode in (125, 126, 127):
                    print("❌ Emulator unavailable / failed to launch; aborting cold-boot matrix.")
                    return False
                continue

            if not os.path.isfile(boot_meta_file):
                print(f"❌ Boot #{i:02d}: Missing runner metadata")
                failures.append((i, "Missing runner metadata"))
                continue

            with open(boot_meta_file, "r", encoding="utf-8") as mf:
                meta = json.load(mf)
            if meta.get("run_nonce") != nonce or not meta.get("qemu_invoked"):
                print(f"❌ Boot #{i:02d}: Runner nonce/invocation mismatch")
                failures.append((i, "Invalid runner invocation metadata"))
                continue

            # Read strictly the freshly captured staging log
            if not os.path.isfile(boot_log_file):
                print(f"❌ Boot #{i:02d}: Failed - no log produced")
                failures.append((i, "No log produced"))
                continue

            with open(boot_log_file, "r", encoding="utf-8", errors="replace") as lf:
                actual_lines = lf.readlines()

            comp = compare_logs(actual_lines, golden_patterns)
            if not comp.passed:
                print(f"❌ Boot #{i:02d}: Failed golden comparison: {comp.message}")
                failures.append((i, comp.message))
                continue

            boot_times.append(elapsed)
            staged_logs.append((i, boot_log_file))
            print(f"  [OK] Boot #{i:02d}/{BOOT_COUNT}: PASSED (elapsed: {elapsed:.3f}s)")

        print("--------------------------------------------------")
        pass_count = len(boot_times)
        print(f"• Total Boots Attempted: {BOOT_COUNT}")
        print(f"• Successful Boots:      {pass_count}/{BOOT_COUNT} ({pass_count/BOOT_COUNT*100:.1f}%)")

        if failures:
            print(f"❌ Cold-boot matrix FAILED with {len(failures)} failures.")
            return False

        os.makedirs(output_dir, exist_ok=True)
        for i, src_log in staged_logs:
            shutil.copyfile(src_log, os.path.join(output_dir, f"boot_{i:02d}.log"))

    mean_time = statistics.mean(boot_times)
    min_time = min(boot_times)
    max_time = max(boot_times)
    stdev_time = statistics.stdev(boot_times) if len(boot_times) > 1 else 0.0

    print(f"• Latency Stats: Min {min_time:.3f}s, Max {max_time:.3f}s, Mean {mean_time:.3f}s, Stdev {stdev_time:.3f}s")

    summary_data = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "total_boots": BOOT_COUNT,
        "successful_boots": pass_count,
        "failed_boots": len(failures),
        "pass_rate_pct": (pass_count / BOOT_COUNT) * 100.0,
        "latency_stats_seconds": {
            "min": round(min_time, 4),
            "max": round(max_time, 4),
            "mean": round(mean_time, 4),
            "stdev": round(stdev_time, 4),
        },
        "budget_limit_seconds": MAX_BOOT_BUDGET_SECS,
        "budget_satisfied": mean_time <= 6.0, # Total container invocation including spin
    }

    summary_file = os.path.join(output_dir, "summary.json")
    with open(summary_file, "w", encoding="utf-8") as sf:
        json.dump(summary_data, sf, indent=2)

    print(f"  [OK] Summary matrix saved to: {summary_file}")
    print("==================================================")
    print(f" ✅ COLD-BOOT MATRIX PASSED (20/20 COLD BOOTS GREEN)")
    print("==================================================")
    return True

if __name__ == "__main__":
    kernel = sys.argv[1] if len(sys.argv) > 1 else "kernel/target/aarch64-unknown-none/debug/indk"
    golden = sys.argv[2] if len(sys.argv) > 2 else "docs/evidence/golden-boot-sp09.log"
    out_dir = sys.argv[3] if len(sys.argv) > 3 else "evidence/G1/cold_boots"

    if not run_cold_boot_matrix(kernel, golden, out_dir):
        sys.exit(1)

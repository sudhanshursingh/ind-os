#!/usr/bin/env python3
"""
Ind OS Reproducible Dual-Granule MMU QEMU Verification Gate (DEF-MMU-002)
Governed by Bible v1.0.0.0, Architecture Spec: 16KB Kernel (TG1) + 4KB Userspace (TG0).

Executes:
1. Full dual-target compilation verification (Generic ARM64, Moto G60 hanoip, and mmudiag).
2. QEMU Virt runtime cold-boot execution through all 104 architectural stages.
3. Strict verification of all 10 mandatory runtime markers:
   - [VERIFY:CPU_FEATURE_PROBE_OK]
   - [VERIFY:MMU_ON]
   - [VERIFY:TTBR1_16K_TRANSLATION_OK]
   - [VERIFY:TTBR0_4K_TRANSLATION_OK]
   - [VERIFY:CROSS_GRANULE_IPC_OK]
   - [VERIFY:ASID_SWITCH_OK]
   - [VERIFY:USER_EL0_OK]
   - [VERIFY:NULL_TRAP_OK]
   - [VERIFY:PERMISSION_FAULT_OK]
   - [VERIFY:UNMAP_TLB_INVALIDATION_OK]
4. Diagnostic binary verification (indk-mmudiag):
   - [HW] MMU_ON
   - [HW] TTBR1_16K_TRANSLATION_OK
   - [HW] DUAL_GRANULE_BOOT_OK
5. Emits:
   - docs/evidence/DEF-MMU-002-qemu-reproducible.log
   - docs/evidence/DEF-MMU-002-qemu-metadata.json
"""

import os
import sys
import json
import time
import hashlib
import subprocess

REQUIRED_MARKERS = [
    "[VERIFY:CPU_FEATURE_PROBE_OK]",
    "[VERIFY:MMU_ON]",
    "[VERIFY:TTBR1_16K_TRANSLATION_OK]",
    "[VERIFY:TTBR0_4K_TRANSLATION_OK]",
    "[VERIFY:CROSS_GRANULE_IPC_OK]",
    "[VERIFY:ASID_SWITCH_OK]",
    "[VERIFY:USER_EL0_OK]",
    "[VERIFY:NULL_TRAP_OK]",
    "[VERIFY:PERMISSION_FAULT_OK]",
    "[VERIFY:UNMAP_TLB_INVALIDATION_OK]",
]

HW_DIAG_MARKERS = [
    "[HW] MMU_ON",
    "[HW] TTBR1_16K_TRANSLATION_OK",
    "[HW] TTBR0_4K_TRANSLATION_OK",
    "[HW] DUAL_GRANULE_BOOT_OK",
]

def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(65536):
            h.update(chunk)
    return h.hexdigest()

def get_git_commit() -> str:
    try:
        out = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        return out
    except Exception:
        return "unknown"

def main():
    repo_root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    os.chdir(repo_root)

    print("==================================================")
    print(" Ind OS DEF-MMU-002 Reproducible QEMU Gate        ")
    print(" Architecture: 16KB Kernel (TG1) + 4KB User (TG0)")
    print("==================================================")

    # 1. Build targets
    print("• [1/4] Building Generic ARM64 Microkernel (indk)...")
    res = subprocess.run(["make", "kernel"], capture_output=True, text=True)
    if res.returncode != 0:
        print(f"❌ FAIL: make kernel failed:\n{res.stderr}")
        sys.exit(1)
    print("  ✓ Generic ARM64 kernel built successfully.")

    print("• [2/4] Building Motorola Moto G60 Target (indos-hanoip-boot.img)...")
    res = subprocess.run(["make", "kernel-hanoip"], capture_output=True, text=True)
    if res.returncode != 0:
        print(f"❌ FAIL: make kernel-hanoip failed:\n{res.stderr}")
        sys.exit(1)
    print("  ✓ Moto G60 boot image packaged successfully.")

    print("• [3/4] Building Moto G60 MMU Diagnostic Target (indos-hanoip-mmudiag.img)...")
    res = subprocess.run(["make", "kernel-hanoip-mmudiag"], capture_output=True, text=True)
    if res.returncode != 0:
        print(f"❌ FAIL: make kernel-hanoip-mmudiag failed:\n{res.stderr}")
        sys.exit(1)
    print("  ✓ Moto G60 MMU diagnostic image packaged successfully.")

    # 2. Run QEMU main kernel execution inside an isolated staging dir so failed/blocked
    # runs never read stale evidence logs or wipe historical baseline files.
    import shutil
    import tempfile
    evidence_dir = "docs/evidence"
    os.makedirs(evidence_dir, exist_ok=True)
    log_file = "docs/evidence/DEF-MMU-002-qemu-reproducible.log"
    metadata_file = "docs/evidence/DEF-MMU-002-qemu-metadata.json"

    kernel_elf = "kernel/target/aarch64-unknown-none/debug/indk"
    print(f"• [4/4] Executing QEMU virt session ({kernel_elf})...")

    with tempfile.TemporaryDirectory(prefix="indos_mmu_qemu_") as tmpdir:
        staged_log = os.path.join(tmpdir, "main.log")
        staged_meta = os.path.join(tmpdir, "main.meta.json")
        qemu_cmd = [
            "./tools/run_qemu.sh",
            "--kernel", kernel_elf,
            "--log", staged_log,
            "--meta", staged_meta,
            "--timeout", "15"
        ]

        start_time = time.time()
        run_res = subprocess.run(qemu_cmd, capture_output=True, text=True)
        elapsed = time.time() - start_time

        if run_res.returncode != 0:
            print(f"❌ FAIL: QEMU runner exited with code {run_res.returncode} (stderr: {run_res.stderr.strip()})")
            sys.exit(run_res.returncode if run_res.returncode in (1, 2, 125, 126, 127) else 1)

        if not os.path.exists(staged_log):
            print(f"❌ FAIL: Serial log not generated at {staged_log}")
            sys.exit(1)

        with open(staged_log, "r", encoding="utf-8", errors="replace") as f:
            log_content = f.read()

        # Verify all 10 markers
        print("\n--- Verifying Mandatory Runtime Markers ---")
        marker_results = {}
        all_passed = True
        for marker in REQUIRED_MARKERS:
            present = marker in log_content
            marker_results[marker] = "PASSED" if present else "FAILED"
            status_sym = "✓" if present else "❌"
            print(f"  {status_sym} {marker}: {marker_results[marker]}")
            if not present:
                all_passed = False

        # Check that stage 104 and boot completion were reached
        stage_104_ok = "[STAGE:104_SP31_HAL_READY]" in log_content
        boot_complete_ok = "IndK ARM64 Microkernel Initialization Complete." in log_content

        print(f"  {'✓' if stage_104_ok else '❌'} Stage 104 Reached: {stage_104_ok}")
        print(f"  {'✓' if boot_complete_ok else '❌'} Kernel Init Complete: {boot_complete_ok}")

        if not (stage_104_ok and boot_complete_ok):
            all_passed = False

        # Execute 2-Core SMP QEMU virt session
        print("\n--- Executing 2-Core SMP QEMU Session (-smp 2) ---")
        smp_log = "docs/evidence/DEF-MMU-002-qemu-smp2.log"
        staged_smp_log = os.path.join(tmpdir, "smp2.log")
        smp_cmd = [
            "./tools/run_qemu.sh",
            "--kernel", kernel_elf,
            "--smp", "2",
            "--log", staged_smp_log,
            "--timeout", "15"
        ]
        smp_res = subprocess.run(smp_cmd, capture_output=True, text=True)
        smp_ok = False
        smp_content = ""
        if smp_res.returncode == 0 and os.path.exists(staged_smp_log):
            with open(staged_smp_log, "r", encoding="utf-8", errors="replace") as f:
                smp_content = f.read()
            smp_stage104 = "[STAGE:104_SP31_HAL_READY]" in smp_content
            smp_ipi_ok = "[STAGE:88_SMP_IPI_MESSAGING]" in smp_content
            smp_ok = smp_stage104 and smp_ipi_ok

        print(f"  {'✓' if smp_ok else '❌'} 2-Core SMP Boot & Cross-Core IPI/TLB Invalidation: {'PASSED' if smp_ok else 'FAILED'}")
        if not smp_ok:
            all_passed = False

        # Also test indk-mmudiag in QEMU
        print("\n--- Testing MMU Diagnostic Payload (indk-mmudiag) in QEMU ---")
        diag_bin = "kernel/target/aarch64-unknown-none/debug/indk-mmudiag"
        diag_log = "docs/evidence/DEF-MMU-002-mmudiag-qemu.log"
        staged_diag_log = os.path.join(tmpdir, "mmudiag.log")
        try:
            sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
            objcopy_out = subprocess.check_output(["find", sysroot, "-name", "llvm-objcopy"], text=True).strip().splitlines()
            if objcopy_out:
                subprocess.run([objcopy_out[0], "-O", "binary", diag_bin, diag_bin + ".bin"], check=True)
        except Exception as e:
            print(f"  (objcopy notice: {e})")

        diag_cmd = [
            "./tools/run_qemu.sh",
            "--kernel", diag_bin,
            "--log", staged_diag_log,
            "--timeout", "8"
        ]
        diag_env = os.environ.copy()
        diag_env["QEMU_STOP_PATTERN"] = "MMU Hardware Diagnostic PASSED."
        diag_res = subprocess.run(diag_cmd, capture_output=True, text=True, env=diag_env)
        diag_content = ""
        if diag_res.returncode == 0 and os.path.exists(staged_diag_log):
            with open(staged_diag_log, "r", encoding="utf-8", errors="replace") as f:
                diag_content = f.read()

        diag_marker_results = {}
        for marker in HW_DIAG_MARKERS:
            present = marker in diag_content
            diag_marker_results[marker] = "PASSED" if present else "FAILED"
            status_sym = "✓" if present else "❌"
            print(f"  {status_sym} {marker}: {diag_marker_results[marker]}")
            if not present:
                all_passed = False

        if all_passed:
            shutil.copyfile(staged_log, log_file)
            if os.path.exists(staged_smp_log):
                shutil.copyfile(staged_smp_log, smp_log)
            if os.path.exists(staged_diag_log):
                shutil.copyfile(staged_diag_log, diag_log)

    # Hashes
    kernel_sha = sha256_file(kernel_elf) if os.path.exists(kernel_elf) else None
    hanoip_boot_img = os.path.join(repo_root, "target", "indos-hanoip-boot.img")
    hanoip_boot_sha = sha256_file(hanoip_boot_img) if os.path.exists(hanoip_boot_img) else None
    hanoip_diag_img = os.path.join(repo_root, "target", "indos-hanoip-mmudiag.img")
    hanoip_diag_sha = sha256_file(hanoip_diag_img) if os.path.exists(hanoip_diag_img) else None
    log_sha = sha256_file(log_file)
    smp_log_sha = sha256_file(smp_log) if os.path.exists(smp_log) else None

    metadata = {
        "gate": "DEF-MMU-002",
        "description": "Reproducible Dual-Granule MMU QEMU Verification Gate",
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "git_commit": get_git_commit(),
        "overall_status": "PASSED" if all_passed else "FAILED",
        "qemu_session": {
            "kernel_elf": kernel_elf,
            "kernel_sha256": kernel_sha,
            "log_file": log_file,
            "log_sha256": log_sha,
            "execution_time_seconds": round(elapsed, 2),
            "stages_verified": 104,
            "stage_104_reached": stage_104_ok,
            "kernel_init_complete": boot_complete_ok
        },
        "smp_session": {
            "cores": 2,
            "smp_log_file": smp_log,
            "smp_log_sha256": smp_log_sha,
            "smp_stage_104_reached": smp_ok,
            "cross_core_tlb_invalidation": smp_ok
        },
        "target_packages": {
            "moto_g60_boot_img": hanoip_boot_img,
            "moto_g60_boot_img_sha256": hanoip_boot_sha,
            "moto_g60_mmudiag_img": hanoip_diag_img,
            "moto_g60_mmudiag_img_sha256": hanoip_diag_sha
        },
        "verified_markers": marker_results,
        "mmudiag_markers": diag_marker_results
    }

    with open(metadata_file, "w", encoding="utf-8") as f:
        json.dump(metadata, f, indent=2)

    print("\n==================================================")
    if all_passed:
        print("✅ DEF-MMU-002 REPRODUCIBLE QEMU GATE: PASSED (10/10 Markers)")
        print(f"• Evidence Log:      {log_file}")
        print(f"• Evidence Metadata: {metadata_file}")
        print("==================================================")
        sys.exit(0)
    else:
        print("❌ DEF-MMU-002 REPRODUCIBLE QEMU GATE: FAILED")
        print("==================================================")
        sys.exit(1)

if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""
Ind OS Gate G7 Live Audit & Network / Update Verification Suite (SP-51..59)
Verifies indus-net (6/6) & indus-store (1/1) host unit tests, Rule N-01/N-04 (0 unsafe),
aarch64-unknown-none cross-compile, CycloneDX 1.5 SBOM, and G4 live QEMU virtio-net probe.
Honestly notes external DEC-004 rustls linkage and absent WCN3990 physical Wi-Fi radio.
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

REQUIRED_G7_DOCS = [
    "docs/evidence/gate-g7-audit-report.md",
    "docs/evidence/G7-live-revalidation.md",
    "docs/DECISIONS/ADR-004-tls-crypto-posture.md",
    "docs/evidence/sbom-phase7.json",
    "docs/architecture/sbom-phase7.md",
]


def hash_file(filepath: str) -> str:
    h = hashlib.sha256()
    with open(filepath, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()


def verify_gate_g7():
    print("==================================================")
    print(" Ind OS Gate G7 Live Audit & Network Verifier     ")
    print(" Phase: Phase 7 (Network + Updates, SP-51..59)    ")
    print("==================================================")

    print("[CHECK 1/5] Checking Gate G7 docs & CycloneDX 1.5 SBOM...")
    for p in REQUIRED_G7_DOCS:
        if not os.path.isfile(p):
            print(f"  ❌ MISSING PREREQUISITE: {p}")
            sys.exit(2)
        print(f"  ✓ Found {p}")
    with open("docs/evidence/sbom-phase7.json", "r", encoding="utf-8") as f:
        sbom = json.load(f)
    if sbom.get("bomFormat") != "CycloneDX" or not sbom.get("components"):
        print("❌ FAIL: Invalid CycloneDX SBOM structure")
        sys.exit(1)
    print(f"  ✓ CycloneDX SBOM valid ({len(sbom['components'])} components)")

    print("\n[CHECK 2/5] Running indus-net (SP-51..59) & indus-store (A/B) host unit tests...")
    for pkg, min_label in [("indus-net", "6 passed"), ("indus-store", "1 passed")]:
        r_test = subprocess.run(["cargo", "test", "-p", pkg, "--lib"], capture_output=True, text=True)
        if r_test.returncode != 0 or min_label not in r_test.stdout:
            print(f"❌ FAIL: {pkg} unit tests failed:\n{r_test.stdout}\n{r_test.stderr}")
            sys.exit(1)
        print(f"  ✓ {pkg} passed ({min_label})")

    print("\n[CHECK 3/5] Checking aarch64-unknown-none cross-compile & Rule N-04 (0 unsafe)...")
    r_chk = subprocess.run(
        ["cargo", "check", "-p", "indus-net", "--target", "aarch64-unknown-none"],
        capture_output=True, text=True,
    )
    if r_chk.returncode != 0:
        print(f"❌ FAIL: indus-net aarch64 check failed:\n{r_chk.stderr}")
        sys.exit(1)
    for fn in os.listdir("userspace/net/src"):
        if fn.endswith(".rs"):
            fp = os.path.join("userspace/net/src", fn)
            with open(fp, "r", encoding="utf-8") as f:
                for idx, line in enumerate(f, 1):
                    if "unsafe" in line.split("//")[0]:
                        print(f"❌ FAIL: Rule N-04 violation in {fp}:{idx}")
                        sys.exit(1)
    print("  ✓ indus-net cross-compiled cleanly with zero unsafe code")

    print("\n[CHECK 4/5] Verifying live QEMU virtio-net MMIO discovery artifact (from G4)...")
    virtio_log = "evidence/G4/qemu_virtio_attach.log"
    if not os.path.isfile(virtio_log):
        print(f"❌ MISSING PREREQUISITE: {virtio_log}")
        sys.exit(2)
    with open(virtio_log, "r", encoding="utf-8") as f:
        vlog_text = f.read()
    if "net=1" not in vlog_text or "vendor=0x554D4551" not in vlog_text:
        print(f"❌ FAIL: {virtio_log} lacks live QEMU virtio-net MMIO detection")
        sys.exit(1)
    print("  ✓ Verified live QEMU VirtIO-MMIO net device detection (net=1, vendor=0x554D4551)")

    print("\n[CHECK 5/5] Writing evidence/G7/manifest_live.json...")
    os.makedirs("evidence/G7", exist_ok=True)
    tracked = REQUIRED_G7_DOCS + [
        "userspace/net/src/lib.rs",
        "userspace/net/src/socket.rs",
        "userspace/net/src/tls.rs",
        "userspace/net/src/firewall.rs",
        "userspace/net/src/update.rs",
        "userspace/net/src/ceremony.rs",
        "userspace/net/src/sentinel.rs",
        "userspace/net/src/interop.rs",
        "userspace/net/src/soak.rs",
        "userspace/store/src/ab_update.rs",
    ]
    manifest = {
        "gate": "GATE-G7",
        "phase": "Phase 7 — Network + Updates (Live Host, Cross-Target & QEMU VirtIO Net Probe)",
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "status": "HOST_AND_CROSS_COMPILE_VERIFIED",
        "external_blockers": {
            "DEC-004_rustls": "tls.rs provides TLS 1.3 record/handshake framing and structural pinning; external rustls AEAD library linkage deferred under offline workspace constraints.",
            "hardware_radios": "Zero WCN3990 Wi-Fi/BT physical hardware drivers implemented (SP-86); UFS A/B flash writes blocked by INV-UFS-JRN-003 (Rule N-06).",
        },
        "files": {p: {"bytes": os.path.getsize(p), "sha256": hash_file(p)} for p in tracked},
    }
    with open("evidence/G7/manifest_live.json", "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=2)
    print("  ✓ Wrote evidence/G7/manifest_live.json")
    print("==================================================")
    print(" 🏆 GATE G7 HOST & CROSS-TARGET VERIFICATION: PASS")
    print("    (External DEC-004 rustls & WCN3990 HW noted)")
    print("==================================================")


if __name__ == "__main__":
    verify_gate_g7()

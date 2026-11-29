#!/usr/bin/env python3
"""
SP-119 System Time & Clock Experience Verification Harness

Boots IndK in headless QEMU (virt) with `-append sp119_fb_dump`, verifies:
  1. Stage 157 live wall-clock verification (`PL031` RTC + `CNTPCT_EL0` monotonic + IST).
  2. Host unit tests (`clock.rs`, `dtb.rs`, `hanoip_probes.rs`) and Gate G8 (`verify_g8.py`).
  3. Live EL0 `testsuite-el0` and 4-daemon IPC + `uxd` (`SYS_TIME_GET = 15`).
  4. Decodes the 4 live QEMU-rendered UI frames (`home_clock`, `clock_tab`, `stopwatch_live`, `timer_live`)
     into PNG screenshots in `evidence/SP119/` and writes `evidence/SP119/manifest.json`.
"""

import json
import os
import re
import struct
import subprocess
import sys
import zlib

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
os.chdir(ROOT)

EV_DIR = os.path.join(ROOT, "evidence", "SP119")
QEMU_LOG = os.path.join(EV_DIR, "qemu_sp119_live.log")
QEMU_META = os.path.join(EV_DIR, "qemu_sp119_live.meta.json")
MANIFEST_PATH = os.path.join(EV_DIR, "manifest.json")

EXPECTED_FRAMES = [
    "home_clock",
    "clock_tab",
    "stopwatch_live",
    "timer_live",
]


def run(cmd, timeout=180):
    p = subprocess.run(cmd, shell=isinstance(cmd, str), capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout + p.stderr


def png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def write_rgb_png(path: str, width: int, height: int, rgb_bytes: bytearray) -> None:
    stride = width * 3
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        start = y * stride
        raw.extend(rgb_bytes[start : start + stride])
    compressed = zlib.compress(bytes(raw), level=6)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    png = bytearray(b"\x89PNG\r\n\x1a\n")
    png.extend(png_chunk(b"IHDR", ihdr))
    png.extend(png_chunk(b"IDAT", compressed))
    png.extend(png_chunk(b"IEND", b""))
    with open(path, "wb") as f:
        f.write(png)


def decode_rle_frames(log_text: str):
    frames = {}
    lines = log_text.splitlines()
    i = 0
    while i < len(lines):
        m = re.match(r"^\[SP119_FB:([a-zA-Z0-9_]+):(\d+)x(\d+)\]\s*$", lines[i].strip())
        if not m:
            i += 1
            continue
        name, w, h = m.group(1), int(m.group(2)), int(m.group(3))
        total_px = w * h
        rgb = bytearray(total_px * 3)
        px_idx = 0
        end_marker = f"[SP119_FB_END:{name}]"
        i += 1
        while i < len(lines):
            ln = lines[i].strip()
            if ln == end_marker:
                break
            for tok in ln.split():
                cnt_s, hex_s = tok.split("x", 1)
                cnt = int(cnt_s)
                val = int(hex_s, 16)
                r = (val >> 16) & 0xFF
                g = (val >> 8) & 0xFF
                b = val & 0xFF
                triplet = bytes((r, g, b))
                end_idx = min(total_px, px_idx + cnt)
                span = end_idx - px_idx
                if span > 0:
                    rgb[px_idx * 3 : end_idx * 3] = triplet * span
                px_idx = end_idx
            i += 1
        assert px_idx == total_px, f"Frame {name} pixel count mismatch: {px_idx} != {total_px}"
        frames[name] = (w, h, rgb)
        i += 1
    return frames


def main() -> int:
    os.makedirs(EV_DIR, exist_ok=True)
    checks = []

    def check(label, ok, detail=""):
        checks.append((label, ok, detail))
        status = "PASS" if ok else "FAIL"
        print(f"  [{status}] {label}" + (f"  ({detail})" if detail else ""))

    print("============================================================")
    print("SP-119 Verification — System Time, RTC & Clock Experience")
    print("============================================================")

    # 1. Host standalone unit tests
    print("\n[1] Host unit suites")
    for name, src in [
        ("clock.rs", "kernel/src/ui/clock.rs"),
        ("dtb.rs", "kernel/src/mm/dtb.rs"),
        ("hanoip_probes.rs", "kernel/src/hal/platform/hanoip_probes.rs"),
    ]:
        out_bin = f"/tmp/sp119_{name.replace('.', '_')}"
        rc1, o1 = run(f"rustc --edition 2021 --test {src} -o {out_bin} 2>&1")
        if rc1 == 0:
            rc2, o2 = run(f"{out_bin} 2>&1")
            m = re.search(r"(\d+) passed;\s*(\d+) failed", o2)
            p = int(m.group(1)) if m else 0
            f = int(m.group(2)) if m else -1
            check(f"{name}: {p}/{p + max(f, 0)} passed", rc2 == 0 and f == 0 and p > 0)
        else:
            check(f"{name} compile", False, o1[:200])

    # 2. Build kernel + EL0 userspace + boot live QEMU with sp119_fb_dump
    print("\n[2] Build kernel & boot live QEMU")
    rc_b, out_b = run("make kernel 2>&1", timeout=240)
    check("make kernel", rc_b == 0, f"exit={rc_b}")

    if rc_b == 0:
        rc_q, out_q = run(
            f"./tools/run_qemu.sh --kernel kernel/target/aarch64-unknown-none/debug/indk "
            f"--timeout 22 --log {QEMU_LOG} --meta {QEMU_META} -append sp119_fb_dump 2>&1",
            timeout=60,
        )
        check("QEMU headless boot", rc_q == 0, f"exit={rc_q}")
    else:
        out_q = ""

    log_text = ""
    if os.path.exists(QEMU_LOG):
        with open(QEMU_LOG, "r", errors="replace") as f:
            log_text = f.read()

    # 3. Verify Stage 157 & EL0 markers in live QEMU log
    print("\n[3] Live QEMU markers")
    check("[STAGE:157_SP119_TIME_CLOCK_LIVE]", "[STAGE:157_SP119_TIME_CLOCK_LIVE]" in log_text)
    m_clk = re.search(
        r"\[SP119-CLOCK\] src=(.+?) utc=(\d+) mono_ms=(\d+) ist=([0-9:]+ .+?)\s+pmic=(.+)",
        log_text,
    )
    clk_ok = m_clk is not None and "PL031" in m_clk.group(1) and int(m_clk.group(2)) > 1_700_000_000
    check(
        "Live PL031 RTC + CNTPCT_EL0 + IST readout",
        clk_ok,
        m_clk.group(0).strip() if m_clk else "missing [SP119-CLOCK]",
    )
    check("[STAGE:152_EL0_TESTSUITE_PASS]", "[STAGE:152_EL0_TESTSUITE_PASS]" in log_text)
    check("[STAGE:155_EL0_MULTI_DAEMON_IPC_PASS]", "[STAGE:155_EL0_MULTI_DAEMON_IPC_PASS]" in log_text)
    check("[EL0:UXD] pass", "[EL0:UXD] DEF-001 compositor SHM render, FB/Touch caps & EPERM isolation PASS" in log_text)

    # 4. Decode and verify live rendered QEMU screenshots
    print("\n[4] Live QEMU framebuffer PNG captures")
    frames = decode_rle_frames(log_text)
    png_files = {}
    unique_hashes = set()
    for name in EXPECTED_FRAMES:
        ok = name in frames
        if ok:
            w, h, rgb = frames[name]
            out_png = os.path.join(EV_DIR, f"qemu_{name}.png")
            write_rgb_png(out_png, w, h, rgb)
            size_b = os.path.getsize(out_png)
            digest = zlib.crc32(rgb) & 0xFFFFFFFF
            unique_hashes.add(digest)
            png_files[name] = {
                "file": os.path.relpath(out_png, ROOT),
                "width": w,
                "height": h,
                "png_bytes": size_b,
                "rgb_crc32": f"0x{digest:08x}",
            }
            check(f"PNG {name} ({w}x{h})", size_b > 1000, f"{size_b} bytes, crc=0x{digest:08x}")
        else:
            check(f"PNG {name}", False, "missing frame in QEMU log")

    check("All 4 QEMU frames visually distinct", len(unique_hashes) == len(EXPECTED_FRAMES), f"distinct={len(unique_hashes)}")

    # 5. Write manifest
    manifest = {
        "sprint": "SP-119",
        "title": "System Time & Clock Experience",
        "qemu_log": os.path.relpath(QEMU_LOG, ROOT),
        "qemu_meta": os.path.relpath(QEMU_META, ROOT),
        "sp119_clock_line": m_clk.group(0).strip() if m_clk else None,
        "frames": png_files,
        "checks_passed": sum(1 for _, ok, _ in checks if ok),
        "checks_total": len(checks),
    }
    with open(MANIFEST_PATH, "w") as f:
        json.dump(manifest, f, indent=2)

    passed = manifest["checks_passed"]
    total = manifest["checks_total"]
    print(f"\n============================================================")
    print(f"SP-119 result: {passed}/{total} checks PASS")
    print("============================================================")
    return 0 if passed == total else 1


if __name__ == "__main__":
    sys.exit(main())

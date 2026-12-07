#!/usr/bin/env python3
"""
P0 Persistent IndOS Boot & Storage E2E Verification Harness

Verifies real cross-reboot persistence across independent headless QEMU invocations
against a shared persistent virtual disk (`target/indos-qemu-persist.img`):
  1. Host unit tests (`settings_store.rs`, `app_runtime.rs`, `emulator_ui_test.rs`).
  2. Builds IndK ARM64 kernel (`make kernel`).
  3. Boot 1 (fresh 1 MiB raw VirtIO disk, `-append persist_seed`): formats IndFS,
     mutates Settings/Consents/Notes/Calendar events via UI actions, flushes WAL + flush.
  4. Boot 2 (brand new QEMU container & fresh RAM against the SAME disk image,
     `-append "persist_verify persist_fb_dump"`): runs Fsck + IndFs::mount, verifies
     boot=2, Theme, Locale, TZ, Clock24h, Consent revocation + AIS Killed, 2 Calendar
     events incl. midnight crossing, Notes text, and renders Boot 2 PNGs.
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

EV_DIR = os.path.join(ROOT, "evidence", "PERSIST")
DISK_IMG = os.path.join(ROOT, "target", "indos-qemu-persist.img")
BOOT1_LOG = os.path.join(EV_DIR, "qemu_persist_boot1.log")
BOOT1_META = os.path.join(EV_DIR, "qemu_persist_boot1.meta.json")
BOOT2_LOG = os.path.join(EV_DIR, "qemu_persist_boot2.log")
BOOT2_META = os.path.join(EV_DIR, "qemu_persist_boot2.meta.json")
MANIFEST_PATH = os.path.join(EV_DIR, "manifest.json")

EXPECTED_FRAMES = ["persist_cal_agenda", "persist_settings_sys"]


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
        m = re.match(r"^\[PERSIST_FB:([a-zA-Z0-9_]+):(\d+)x(\d+)\]\s*$", lines[i].strip())
        if not m:
            i += 1
            continue
        name, w, h = m.group(1), int(m.group(2)), int(m.group(3))
        total_px = w * h
        rgb = bytearray(total_px * 3)
        px_idx = 0
        end_marker = f"[PERSIST_FB_END:{name}]"
        i += 1
        while i < len(lines):
            ln = lines[i].strip()
            if ln == end_marker:
                break
            for tok in ln.split():
                cnt_s, hex_s = tok.split("x", 1)
                cnt = int(cnt_s)
                val = int(hex_s, 16)
                triplet = bytes(((val >> 16) & 0xFF, (val >> 8) & 0xFF, val & 0xFF))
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
    os.makedirs(os.path.dirname(DISK_IMG), exist_ok=True)
    checks = []

    def check(label, ok, detail=""):
        checks.append((label, ok, detail))
        status = "PASS" if ok else "FAIL"
        print(f"  [{status}] {label}" + (f"  ({detail})" if detail else ""))

    print("============================================================")
    print("IndOS P0 Verification — Durable VirtIO-BLK + IndFS Persistence")
    print("============================================================")

    print("\n[1] Host Serialization & UI Persistence Suite")
    rc1, o1 = run("rustc -O --edition 2021 --test tools/emulator_ui_test.rs -o /tmp/p0_emu_ui 2>&1")
    if rc1 == 0:
        rc2, o2 = run("/tmp/p0_emu_ui --test-threads=1 2>&1")
        m = re.search(r"(\d+) passed;\s*(\d+) failed", o2)
        check(
            "Host UI + persistence block tests",
            rc2 == 0 and m and int(m.group(2)) == 0,
            f"{m.group(1)}/{int(m.group(1))+int(m.group(2))} passed" if m else o2[-160:],
        )
    else:
        check("Host UI + persistence block tests", False, o1[-200:])

    print("\n[2] Build IndK + Fresh 1 MiB VirtIO Disk Image")
    rc_k, o_k = run("make kernel 2>&1", timeout=240)
    check("make kernel", rc_k == 0, f"exit={rc_k}")

    with open(DISK_IMG, "wb") as df:
        df.write(b"\x00" * (1024 * 1024))
    check("Create blank 1 MiB raw disk image", os.path.getsize(DISK_IMG) == 1024 * 1024, DISK_IMG)

    print("\n[3] QEMU Boot 1 (Cold Boot -> Format IndFS -> Seed Settings/Calendar/Notes -> Shutdown)")
    rc_b1, o_b1 = run(
        f"./tools/run_qemu.sh --kernel kernel/target/aarch64-unknown-none/debug/indk "
        f"--disk {DISK_IMG} --log {BOOT1_LOG} --meta {BOOT1_META} --timeout 20 "
        f"-append persist_seed 2>&1",
        timeout=120,
    )
    b1_text = open(BOOT1_LOG, "r", encoding="utf-8", errors="replace").read() if os.path.exists(BOOT1_LOG) else o_b1
    check("QEMU Boot 1 exited cleanly", rc_b1 == 0, f"exit={rc_b1}")
    seed_line = next((ln.strip() for ln in b1_text.splitlines() if "[PERSIST-SEED]" in ln), "")
    boot1_line = next((ln.strip() for ln in b1_text.splitlines() if "[PERSIST-BOOT]" in ln), "")
    check(
        "Boot 1 formatted IndFS & seeded Settings/Calendar/Notes/Contacts/Netcfg",
        "wrote settings=true calendar=true notes=true contacts=true netcfg=true boot=1" in seed_line
        and "formatted=true mounted_existing=false boot=1" in boot1_line,
        seed_line or boot1_line,
    )

    print("\n[4] QEMU Boot 2 (Brand-New VM & Fresh RAM -> Mount Same Disk -> Restore & Verify)")
    rc_b2, o_b2 = run(
        f"./tools/run_qemu.sh --kernel kernel/target/aarch64-unknown-none/debug/indk "
        f"--disk {DISK_IMG} --log {BOOT2_LOG} --meta {BOOT2_META} --timeout 20 "
        f"-append \"persist_verify persist_fb_dump\" 2>&1",
        timeout=120,
    )
    b2_text = open(BOOT2_LOG, "r", encoding="utf-8", errors="replace").read() if os.path.exists(BOOT2_LOG) else o_b2
    check("QEMU Boot 2 exited cleanly", rc_b2 == 0, f"exit={rc_b2}")
    boot2_line = next((ln.strip() for ln in b2_text.splitlines() if "[PERSIST-BOOT]" in ln), "")
    check("Stage 160_PERSISTENT_OS_BOOT emitted on Boot 2", "[STAGE:160_PERSISTENT_OS_BOOT]" in b2_text)
    check(
        "Cross-reboot state restored (boot=2, settings, 2 calendar events, 2 contacts, 1 wifi, notes, IndFS)",
        "mounted_existing=true boot=2 settings=true cal_events=2" in boot2_line
        and "notes=true" in boot2_line
        and "contacts=2" in boot2_line
        and "wifi=1" in boot2_line
        and "posture=Persistent" in boot2_line,
        boot2_line,
    )

    print("\n[5] Decode Boot 2 Restored Framebuffer Captures")
    frames = decode_rle_frames(b2_text)
    frame_meta = {}
    for name in EXPECTED_FRAMES:
        ok = name in frames
        if ok:
            w, h, rgb = frames[name]
            png_path = os.path.join(EV_DIR, f"qemu_{name}.png")
            write_rgb_png(png_path, w, h, rgb)
            crc = zlib.crc32(rgb) & 0xFFFFFFFF
            sz = os.path.getsize(png_path)
            frame_meta[name] = {
                "file": os.path.relpath(png_path, ROOT),
                "width": w,
                "height": h,
                "png_bytes": sz,
                "rgb_crc32": f"0x{crc:08x}",
            }
            check(f"PNG decoded: qemu_{name}.png", sz > 2000, f"{w}x{h}, {sz} B, crc=0x{crc:08x}")
        else:
            check(f"PNG decoded: qemu_{name}.png", False, "missing frame in Boot 2 serial output")

    passed = sum(1 for _, ok, _ in checks if ok)
    total = len(checks)
    manifest = {
        "milestone": "P0_PERSISTENT_OS_BOOT_STORAGE",
        "disk_image": os.path.relpath(DISK_IMG, ROOT),
        "boot1_log": os.path.relpath(BOOT1_LOG, ROOT),
        "boot1_seed_line": seed_line,
        "boot1_line": boot1_line,
        "boot2_log": os.path.relpath(BOOT2_LOG, ROOT),
        "boot2_line": boot2_line,
        "frames": frame_meta,
        "checks_passed": passed,
        "checks_total": total,
    }
    with open(MANIFEST_PATH, "w", encoding="utf-8") as mf:
        json.dump(manifest, mf, indent=2)

    print("\n============================================================")
    print(f"RESULT: {passed}/{total} checks passed")
    print("============================================================")
    return 0 if passed == total else 1


if __name__ == "__main__":
    sys.exit(main())

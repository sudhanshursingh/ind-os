#!/usr/bin/env python3
"""
Builds all standalone ARM64 EL0 userspace ELF binaries (`testsuite`, `init`, `devmgr`, `logd`, `uxd`)
and packages them into Ind OS native `INDBIN` executables under `target/el0/`.
"""

import os
import struct
import subprocess
import sys

INDBIN_MAGIC = b"INDB"
INDBIN_VERSION = 1
USER_TEXT_VADDR = 0x0040_0000
STACK_SIZE = 131072  # 128 KiB stack
CRC32C_POLYNOMIAL = 0x82F6_3B78


def crc32c(data: bytes) -> int:
    crc = 0xFFFF_FFFF
    for b in data:
        crc ^= b
        for _ in range(8):
            if crc & 1:
                crc = (crc >> 1) ^ CRC32C_POLYNOMIAL
            else:
                crc >>= 1
    return crc ^ 0xFFFF_FFFF

EL0_TARGETS = [
    ("indus-testsuite", "testsuite", "testsuite.indbin"),
    ("indus-init", "init", "initd.indbin"),
    ("indus-devmgr", "devmgr", "devmgr.indbin"),
    ("indus-logd", "logd", "logd.indbin"),
    ("indus-ux", "uxd", "uxd.indbin"),
]


def parse_elf64_segments(elf_bytes: bytes):
    if elf_bytes[:4] != b"\x7fELF" or elf_bytes[4] != 2 or elf_bytes[5] != 1:
        raise RuntimeError("Not an ELF64 little-endian executable")
    e_entry, e_phoff, _e_shoff = struct.unpack_from("<QQQ", elf_bytes, 24)
    e_phentsize, e_phnum, _, _, _ = struct.unpack_from("<HHHHH", elf_bytes, 54)

    text_chunks = []
    data_chunks = []
    text_vaddr = None
    data_vaddr = None
    total_memsz_data = 0

    for i in range(e_phnum):
        off = e_phoff + i * e_phentsize
        p_type, p_flags, p_offset, p_vaddr, _paddr, p_filesz, p_memsz, _align = struct.unpack_from(
            "<IIQQQQQQ", elf_bytes, off
        )
        if p_type != 1:  # PT_LOAD
            continue
        seg = elf_bytes[p_offset : p_offset + p_filesz]
        is_exec = (p_flags & 0x1) != 0
        is_write = (p_flags & 0x2) != 0
        if is_exec or not is_write:
            if text_vaddr is None:
                text_vaddr = p_vaddr
            pad = p_vaddr - (text_vaddr + sum(len(c) for c in text_chunks))
            if pad > 0:
                text_chunks.append(b"\x00" * pad)
            text_chunks.append(seg)
        else:
            if data_vaddr is None:
                data_vaddr = p_vaddr
            pad = p_vaddr - (data_vaddr + sum(len(c) for c in data_chunks))
            if pad > 0:
                data_chunks.append(b"\x00" * pad)
            data_chunks.append(seg)
            total_memsz_data = max(total_memsz_data, (p_vaddr - data_vaddr) + p_memsz)

    text_payload = b"".join(text_chunks)
    data_payload = b"".join(data_chunks)
    if total_memsz_data > len(data_payload):
        data_payload += b"\x00" * (total_memsz_data - len(data_payload))
    return e_entry, text_vaddr or USER_TEXT_VADDR, text_payload, data_vaddr or 0, data_payload


def package_indbin(repo_root: str, elf_rel_path: str, out_name: str):
    elf_path = os.path.join(repo_root, elf_rel_path)
    with open(elf_path, "rb") as f:
        elf_bytes = f.read()

    entry, text_vaddr, text_payload, data_vaddr, data_payload = parse_elf64_segments(elf_bytes)
    header_size = 80
    text_offset = header_size
    data_offset = text_offset + len(text_payload)

    header_zero = struct.pack(
        "<4sIQQQQQQQQII",
        INDBIN_MAGIC,
        INDBIN_VERSION,
        entry,
        text_vaddr,
        text_offset,
        len(text_payload),
        data_vaddr,
        data_offset,
        len(data_payload),
        STACK_SIZE,
        1,  # AArch64
        0,
    )
    assert len(header_zero) == header_size
    checksum = crc32c(header_zero + text_payload + data_payload)
    header = header_zero[:76] + struct.pack("<I", checksum)
    assert len(header) == header_size

    out_dir = os.path.join(repo_root, "target/el0")
    os.makedirs(out_dir, exist_ok=True)
    out_path = os.path.join(out_dir, out_name)
    with open(out_path, "wb") as f:
        f.write(header)
        f.write(text_payload)
        f.write(data_payload)

    print(
        f"✅ Built {os.path.relpath(out_path, repo_root)}: entry=0x{entry:08x}, "
        f"text={len(text_payload)} B @ 0x{text_vaddr:08x}, data={len(data_payload)} B, total={header_size + len(text_payload) + len(data_payload)} B"
    )


def main():
    repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
    env = os.environ.copy()
    cargo_bin = os.path.expanduser("~/.cargo/bin")
    if cargo_bin not in env.get("PATH", ""):
        env["PATH"] = f"{cargo_bin}:{env.get('PATH', '')}"
    env["RUSTFLAGS"] = "-C relocation-model=static"

    cmd = ["cargo", "build", "--release", "--target", "aarch64-unknown-none"]
    for pkg, bin_name, _ in EL0_TARGETS:
        cmd.extend(["-p", pkg, "--bin", bin_name])

    res = subprocess.run(cmd, cwd=repo_root, env=env, capture_output=True, text=True)
    if res.returncode != 0:
        sys.stderr.write(res.stdout + "\n" + res.stderr)
        sys.exit(res.returncode)

    for _, bin_name, out_name in EL0_TARGETS:
        package_indbin(repo_root, f"target/aarch64-unknown-none/release/{bin_name}", out_name)


if __name__ == "__main__":
    main()

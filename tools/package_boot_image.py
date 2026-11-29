#!/usr/bin/env python3
"""
Ind OS Android Boot Image Packager & DRAM Geometry Gate
Target: Motorola Moto G60 (hanoip / Qualcomm SM7150 Snapdragon 732G)
Complies with Qualcomm ABOOT / LK Boot Image Standard (INV-BOOT-001, Rule N-06)

Embeds:
  - Header v2 & v3 (Android Boot Image Standard)
  - Pure Rust ARM64 IndK microkernel binary (aarch64-indk)
  - Qualcomm SM7150-AC Device Tree Blob (hanoip.dtb, magic 0xd00dfeed)
  - Initial Ramdisk Payload (when present/required)
"""

import os
import sys
import struct
import hashlib

# ==============================================================================
# Hardware DRAM Architecture & Packaging Policy Constants
# ==============================================================================
QUALCOMM_PAGE_SIZE = 4096

# Physical DRAM memory bounds for Qualcomm SM7150
SM7150_DRAM_BASE = 0x80000000
# Early bootstrap memory ceiling mapped in TTBR1 (128 MB DRAM window 0x8000_0000..0x8800_0000)
SM7150_EARLY_MEMORY_CEILING = int(os.environ.get("INDK_EARLY_MEM_CEILING", hex(0x88000000)), 16)

# Configurable Guard-Band policy between adjacent populated memory segments (default: 1 MB)
GUARD_BAND_BYTES = int(os.environ.get("INDK_GUARD_BAND_BYTES", str(1024 * 1024)))

# Kernel load configuration
KERNEL_OFFSET = 0x00080000
KERNEL_ADDR = SM7150_DRAM_BASE + KERNEL_OFFSET

# In-memory kernel static + dynamic early bootstrap reserve:
# .text + .rodata + .data + .bss + 512KB stack (0x8008_0000..0x802C_0000 = 2.25 MB)
# + 1 MB heap (0x802C_0000..0x803C_0000) + 256 KB early page tables (0x803C_0000..0x8040_0000)
# Total protected kernel early runway: 0x0038_0000 (3.50 MB).
# With 1 MB guard band, next segment cannot start below 0x8050_0000.
KERNEL_STATIC_RESERVE_BYTES = 0x00380000

# Ramdisk load configuration
RAMDISK_OFFSET = 0x01000000
RAMDISK_ADDR = SM7150_DRAM_BASE + RAMDISK_OFFSET

# DTB load configuration
DTB_OFFSET = 0x01f00000
DTB_ADDR = SM7150_DRAM_BASE + DTB_OFFSET

TAGS_OFFSET = 0x00000100
TAGS_ADDR = SM7150_DRAM_BASE + TAGS_OFFSET
ANDROID_OS_VERSION = 469762474  # Android 11+ (GKI base)

def pad_to_page(data: bytes, page_size: int = QUALCOMM_PAGE_SIZE) -> bytes:
    remainder = len(data) % page_size
    if remainder == 0:
        return data
    return data + b'\x00' * (page_size - remainder)

def locate_asset(asset_name: str, fallback_paths: list) -> str:
    for path in fallback_paths:
        if os.path.exists(path) and os.path.getsize(path) > 0:
            return path
    return ""

def validate_dtb_header(dtb_bytes: bytes) -> tuple[bool, str]:
    """Validates DTB big-endian magic (0xd00dfeed) and internal totalsize field."""
    if len(dtb_bytes) < 40:
        return False, f"DTB buffer too small ({len(dtb_bytes)} bytes, minimum 40 bytes)"
    magic = dtb_bytes[:4]
    if magic != b'\xd0\x0d\xfe\xed':
        return False, f"Invalid DTB magic 0x{magic.hex()} (expected 0xd00dfeed)"
    totalsize = struct.unpack('>I', dtb_bytes[4:8])[0]
    if totalsize <= 40:
        return False, f"DTB header totalsize ({totalsize} bytes) is <= 40"
    if totalsize > len(dtb_bytes):
        return False, f"DTB header totalsize ({totalsize} bytes) exceeds buffer length ({len(dtb_bytes)} bytes)"
    return True, f"Valid DTB (magic 0xd00dfeed, totalsize {totalsize:,} bytes)"

class MemorySegment:
    def __init__(self, name: str, start: int, payload_len: int, memory_reserved_len: int = 0):
        self.name = name
        self.start = start
        self.payload_len = payload_len
        self.effective_len = max(payload_len, memory_reserved_len)
        self.start_aligned = (start // QUALCOMM_PAGE_SIZE) * QUALCOMM_PAGE_SIZE
        self.end_aligned = ((start + self.effective_len + QUALCOMM_PAGE_SIZE - 1) // QUALCOMM_PAGE_SIZE) * QUALCOMM_PAGE_SIZE

    @property
    def is_populated(self) -> bool:
        return self.effective_len > 0

    @property
    def span_bytes(self) -> int:
        return self.end_aligned - self.start_aligned

def validate_dram_geometry(segments: list[MemorySegment]) -> tuple[bool, list[str]]:
    """
    Validates page-aligned [start, end) intervals:
    1. Arithmetic overflow and valid memory bounds [SM7150_DRAM_BASE, SM7150_EARLY_MEMORY_CEILING)
    2. Overlapping populated segments
    3. Guard-band policy between adjacent populated segments
    """
    errors = []
    populated = [s for s in segments if s.is_populated]

    # 1. Bounds and arithmetic checks
    for s in populated:
        if s.start != s.start_aligned:
            errors.append(f"Segment '{s.name}' start address 0x{s.start:08X} is not 4KB page aligned")
        if s.start < SM7150_DRAM_BASE:
            errors.append(f"Segment '{s.name}' start 0x{s.start:08X} is below DRAM base 0x{SM7150_DRAM_BASE:08X}")
        if s.end_aligned > SM7150_EARLY_MEMORY_CEILING:
            errors.append(f"Segment '{s.name}' end 0x{s.end_aligned:08X} exceeds early memory ceiling 0x{SM7150_EARLY_MEMORY_CEILING:08X}")
        if s.end_aligned <= s.start_aligned:
            errors.append(f"Segment '{s.name}' has invalid or overflowing range: [0x{s.start_aligned:08X}, 0x{s.end_aligned:08X})")

    # 2. Overlap checks
    for i in range(len(populated)):
        for j in range(i + 1, len(populated)):
            s1 = populated[i]
            s2 = populated[j]
            overlap_start = max(s1.start_aligned, s2.start_aligned)
            overlap_end = min(s1.end_aligned, s2.end_aligned)
            if overlap_start < overlap_end:
                overlap_bytes = overlap_end - overlap_start
                errors.append(
                    f"COLLISION: '{s1.name}' [0x{s1.start_aligned:08X}, 0x{s1.end_aligned:08X}) and "
                    f"'{s2.name}' [0x{s2.start_aligned:08X}, 0x{s2.end_aligned:08X}) "
                    f"OVERLAP by {overlap_bytes:,} bytes (0x{overlap_bytes:X})!"
                )

    # 3. Guard-band checks
    sorted_segments = sorted(populated, key=lambda s: s.start_aligned)
    for i in range(len(sorted_segments) - 1):
        curr_seg = sorted_segments[i]
        next_seg = sorted_segments[i + 1]
        gap = next_seg.start_aligned - curr_seg.end_aligned
        if gap < 0:
            pass  # Already reported as collision
        elif gap < GUARD_BAND_BYTES:
            errors.append(
                f"GUARD BAND VIOLATION: Gap between '{curr_seg.name}' [end: 0x{curr_seg.end_aligned:08X}] "
                f"and '{next_seg.name}' [start: 0x{next_seg.start_aligned:08X}] is {gap:,} bytes "
                f"(configured policy minimum: {GUARD_BAND_BYTES:,} bytes / {GUARD_BAND_BYTES // 1024} KB)"
            )

    return len(errors) == 0, errors

def print_geometry_report(segments: list[MemorySegment], dtb_status: str, is_valid: bool, errors: list[str]):
    print("=" * 106)
    print(" Ind OS Physical DRAM Geometry & Boot Contract Validation (Rule N-06)")
    print(" Architecture: Qualcomm Snapdragon 732G (SM7150-AC / hanoip)")
    print(f" DRAM Base: 0x{SM7150_DRAM_BASE:08X} | Ceiling: 0x{SM7150_EARLY_MEMORY_CEILING:08X} | Guard Band: {GUARD_BAND_BYTES:,} bytes")
    print("=" * 106)
    print(f" {'Segment':<16} {'Physical Start':<16} {'Physical End':<16} {'Aligned Span':<16} {'Payload Size':<16} {'Status':<12}")
    print("-" * 106)

    populated_names = {s.name for s in segments if s.is_populated}
    for s in segments:
        if not s.is_populated:
            print(f" {s.name:<16} {'[NOT POPULATED]':<16} {'-':<16} {'0 bytes':<16} {'0 bytes':<16} {'[EMPTY]':<12}")
            continue
        has_err = any(s.name in err for err in errors)
        status = "[FAIL]" if has_err else "[OK]"
        print(f" {s.name:<16} 0x{s.start_aligned:08X}{'':<6} 0x{s.end_aligned:08X}{'':<6} {s.span_bytes:>10,} B    {s.payload_len:>10,} B    {status:<12}")

    print("-" * 106)
    print(f" DTB Integrity: {dtb_status}")
    print("-" * 106)

    if not is_valid:
        print(" ❌ DRAM GEOMETRY VIOLATIONS DETECTED:")
        for idx, err in enumerate(errors, 1):
            print(f"    {idx}. {err}")
        print("=" * 106)
    else:
        print(" ✓ DRAM GEOMETRY VALIDATION PASSED: All intervals disjoint, page-aligned, within ceiling.")
        print("=" * 106)

def load_payload_assets(workspace_root: str):
    """Locates and loads DTB and Ramdisk payloads."""
    dtb_candidates = [
        os.path.join(workspace_root, "tools", "hanoip_assets", "hanoip.dtb"),
        os.path.join(workspace_root, "target", "hanoip.dtb"),
        "/Users/dhan/Downloads/vendor_boot.img",
    ]
    dtb_path = locate_asset("hanoip.dtb", dtb_candidates)
    dtb_bytes = b""
    if dtb_path.endswith(".dtb"):
        with open(dtb_path, "rb") as f:
            dtb_bytes = f.read()
    elif dtb_path.endswith("vendor_boot.img"):
        with open(dtb_path, "rb") as f:
            f.seek(8192)
            dtb_bytes = f.read(343054)

    # Sovereign Ind OS layout: Zero-ramdisk by default (Rule N-06, Pure Clean TCB).
    # IndK does not mount or execute Android stock ramdisk.
    # If explicitly requested via INDK_BUNDLE_STOCK_RAMDISK=1, loads stock_ramdisk.img.
    ramdisk_bytes = b""
    if os.environ.get("INDK_BUNDLE_STOCK_RAMDISK", "0") == "1":
        ramdisk_candidates = [
            os.path.join(workspace_root, "tools", "hanoip_assets", "stock_ramdisk.img"),
            os.path.join(workspace_root, "target", "stock_ramdisk.img"),
            "/Users/dhan/Downloads/boot.img",
        ]
        rd_path = locate_asset("stock_ramdisk.img", ramdisk_candidates)
        if rd_path.endswith(".img") and "boot" not in os.path.basename(rd_path):
            with open(rd_path, "rb") as f:
                ramdisk_bytes = f.read()
        elif rd_path.endswith("boot.img"):
            with open(rd_path, "rb") as f:
                f.seek(4096 + 48091136)
                ramdisk_bytes = f.read(16978469)

    return dtb_bytes, ramdisk_bytes

def package_boot_image(kernel_path: str, output_path: str, check_only: bool = False) -> bool:
    if not os.path.exists(kernel_path):
        print(f"❌ Error: Kernel binary not found at {kernel_path}")
        sys.exit(1)

    with open(kernel_path, "rb") as f:
        kernel_bytes = f.read()

    kernel_size = len(kernel_bytes)

    script_dir = os.path.dirname(os.path.abspath(__file__))
    workspace_root = os.path.dirname(script_dir)
    dtb_bytes, ramdisk_bytes = load_payload_assets(workspace_root)

    # 1. Validate DTB internal header
    dtb_valid, dtb_status = validate_dtb_header(dtb_bytes) if dtb_bytes else (True, "No DTB provided")

    # 2. Build Memory Segments
    segments = [
        MemorySegment("Kernel (IndK)", KERNEL_ADDR, kernel_size, KERNEL_STATIC_RESERVE_BYTES),
        MemorySegment("Ramdisk", RAMDISK_ADDR, len(ramdisk_bytes)),
        MemorySegment("DTB (SM7150)", DTB_ADDR, len(dtb_bytes)),
    ]

    # 3. Perform DRAM Geometry Gate Validation
    geometry_valid, geometry_errors = validate_dram_geometry(segments)
    if not dtb_valid:
        geometry_errors.append(f"DTB Header Violation: {dtb_status}")

    overall_valid = geometry_valid and dtb_valid
    print_geometry_report(segments, dtb_status, overall_valid, geometry_errors)

    if not overall_valid:
        print("\n❌ ABORT: Boot image packaging rejected by DRAM Safety Gate.")
        print("   Refusing to generate or overwrite boot images with conflicting memory contracts.")
        if check_only:
            return False
        sys.exit(1)

    if check_only:
        print("\n✓ DRAM Safety Gate: Dry-run check PASSED.")
        return True

    # 4. Generate Images if validation passes
    padded_kernel = pad_to_page(kernel_bytes)
    padded_ramdisk = pad_to_page(ramdisk_bytes)
    padded_dtb = pad_to_page(dtb_bytes)
    ramdisk_size = len(ramdisk_bytes)

    # Command line
    cmdline = b"console=ttyMSM0,115200 earlycon=msm_geni_serial,0x0a880000 androidboot.hardware=qcom androidboot.console=ttyMSM0"
    cmdline_padded_v2 = cmdline.ljust(512, b'\x00')
    cmdline_padded_v3 = cmdline.ljust(1536, b'\x00')
    extra_cmdline_padded = b'\x00' * 1024
    name_padded = b"IndOS-v0.1-G9".ljust(16, b'\x00')

    # SHA-1 hash for image ID
    hasher = hashlib.sha1()
    hasher.update(kernel_bytes)
    hasher.update(ramdisk_bytes)
    hasher.update(dtb_bytes)
    image_id = hasher.digest().ljust(32, b'\x00')

    # Version 2 Boot Image
    hdr_v2 = struct.pack(
        '<8s10I16s512s32s1024sIQIIQ',
        b'ANDROID!',
        kernel_size,
        KERNEL_ADDR,
        ramdisk_size,
        RAMDISK_ADDR,
        0, 0,
        TAGS_ADDR,
        QUALCOMM_PAGE_SIZE,
        2,  # Header version 2
        ANDROID_OS_VERSION,
        name_padded,
        cmdline_padded_v2,
        image_id,
        extra_cmdline_padded,
        0,  # recovery_dtbo_size
        0,  # recovery_dtbo_offset
        1660, # header_size
        len(dtb_bytes),  # dtb_size
        DTB_ADDR         # dtb_addr
    )
    padded_header_v2 = pad_to_page(hdr_v2)
    final_image_v2 = padded_header_v2 + padded_kernel + padded_ramdisk + padded_dtb

    os.makedirs(os.path.dirname(os.path.abspath(output_path)), exist_ok=True)
    with open(output_path, "wb") as f:
        f.write(final_image_v2)

    # Version 3 Boot Image
    hdr_v3 = struct.pack(
        '<8s4I4II1536s',
        b'ANDROID!',
        kernel_size,
        ramdisk_size,
        ANDROID_OS_VERSION,
        1580,  # header_size
        0, 0, 0, 0,
        3,  # Header version 3
        cmdline_padded_v3
    )
    padded_header_v3 = pad_to_page(hdr_v3)
    final_image_v3 = padded_header_v3 + padded_kernel + padded_ramdisk

    v3_output_path = output_path.replace(".img", "-v3.img")
    with open(v3_output_path, "wb") as f:
        f.write(final_image_v3)

    # Vendor Boot v3 (`VNDRBOOT` for Moto G60 `vendor_boot_a`/`vendor_boot_b` paired with `-v3.img`)
    # Carries clean `hanoip.dtb` (no stock Android vendor ramdisk payload by default under Rule N-06).
    vendor_ramdisk_bytes = b""
    if output_path.endswith("-boot.img"):
        vendor_boot_path = output_path[:-len("-boot.img")] + "-vendor_boot.img"
    elif output_path.endswith(".img"):
        vendor_boot_path = output_path[:-4] + "-vendor_boot.img"
    else:
        vendor_boot_path = output_path + "-vendor_boot.img"
    vndr_cmdline_padded = cmdline.ljust(2048, b"\x00")
    vndr_name_padded = b"IndOS-v0.1-vndr".ljust(16, b"\x00")
    # vendor_boot_img_hdr_v3 = 2112 bytes packed little-endian (`header_version = 3`).
    hdr_vendor_v3 = struct.pack(
        "<8s5I2048sI16sIIQ",
        b"VNDRBOOT",
        3,                      # header_version
        QUALCOMM_PAGE_SIZE,     # page_size
        KERNEL_ADDR,            # kernel_addr
        RAMDISK_ADDR,           # ramdisk_addr
        len(vendor_ramdisk_bytes),
        vndr_cmdline_padded,
        TAGS_ADDR,
        vndr_name_padded,
        2112,                   # header_size
        len(dtb_bytes),         # dtb_size
        DTB_ADDR,               # dtb_addr
    )
    final_vendor_v3 = pad_to_page(hdr_vendor_v3) + vendor_ramdisk_bytes + padded_dtb
    with open(vendor_boot_path, "wb") as f:
        f.write(final_vendor_v3)

    print("==================================================")
    print(" Ind OS Boot Image Packaging Successful          ")
    print("==================================================")
    print(f" Target Device:     Motorola Moto G60 (hanoip / SM7150)")
    print(f" Page Size:         {QUALCOMM_PAGE_SIZE} bytes")
    print(f" Kernel Load:       0x{KERNEL_ADDR:08X} ({kernel_size:,} bytes)")
    print(f" Ramdisk Load:      0x{RAMDISK_ADDR:08X} ({ramdisk_size:,} bytes)")
    print(f" DTB Load:          0x{DTB_ADDR:08X} ({len(dtb_bytes):,} bytes)")
    print(f" [V2 Image]:        {output_path} ({len(final_image_v2):,} bytes / {round(len(final_image_v2)/1024/1024, 2)} MB)")
    print(f" [V3 Image]:        {v3_output_path} ({len(final_image_v3):,} bytes / {round(len(final_image_v3)/1024/1024, 2)} MB)")
    print(f" [VendorBoot V3]:   {vendor_boot_path} ({len(final_vendor_v3):,} bytes / {round(len(final_vendor_v3)/1024/1024, 2)} MB)")
    print("==================================================")
    return True

if __name__ == "__main__":
    check_only_flag = "--check-only" in sys.argv
    args = [a for a in sys.argv[1:] if a != "--check-only"]

    kernel = "target/indk-hanoip.bin"
    output = "target/indos-hanoip-boot.img"

    if len(args) > 0:
        kernel = args[0]
    if len(args) > 1:
        output = args[1]

    ok = package_boot_image(kernel, output, check_only=check_only_flag)
    if not ok:
        sys.exit(1)


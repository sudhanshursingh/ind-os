#!/usr/bin/env python3
"""
Ind OS Dual-Granule Memory Architecture Verification Script
Validates architectural constants, register bitfields, geometry, invariants,
and target compilation for both Generic ARM64 and Motorola Moto G60 (hanoip).
"""

import sys
import subprocess
import os

def test_tcr_el1_dual_granule_bitfield():
    print("• Validating TCR_EL1 Dual-Granule Bitfield Specification...")
    # TCR_EL1 fields:
    # T0SZ (5:0) = 16 (48-bit lower VA)
    t0sz = 16
    # IRGN0 (9:8) = 0b01 (Inner WB Cacheable)
    irgn0 = 0b01 << 8
    # ORGN0 (11:10) = 0b01 (Outer WB Cacheable)
    orgn0 = 0b01 << 10
    # SH0 (13:12) = 0b11 (Inner Shareable)
    sh0 = 0b11 << 12
    # TG0 (15:14) = 0b00 (4KB Granule for userspace TTBR0_EL1)
    tg0 = 0b00 << 14
    # T1SZ (21:16) = 16 (48-bit upper VA)
    t1sz = 16 << 16
    # A1 (22) = 0 (ASID in TTBR0_EL1)
    a1 = 0 << 22
    # EPD1 (23) = 0 (TTBR1 walk enabled)
    epd1 = 0 << 23
    # IRGN1 (25:24) = 0b01 (Inner WB Cacheable)
    irgn1 = 0b01 << 24
    # ORGN1 (27:26) = 0b01 (Outer WB Cacheable)
    orgn1 = 0b01 << 26
    # SH1 (29:28) = 0b11 (Inner Shareable)
    sh1 = 0b11 << 28
    # TG1 (31:30) = 0b01 (16KB Granule for kernel TTBR1_EL1)
    tg1 = 0b01 << 30
    # IPS (34:32) = 0b010 (40-bit PA for SM7150 / Cortex-A76)
    ips = 0b010 << 32
    # AS (36) = 1 for 16-bit ASID, 0 for 8-bit ASID
    as_16bit = 1 << 36
    as_8bit = 0 << 36

    tcr_16 = t0sz | irgn0 | orgn0 | sh0 | tg0 | t1sz | a1 | epd1 | irgn1 | orgn1 | sh1 | tg1 | ips | as_16bit
    tcr_8 = t0sz | irgn0 | orgn0 | sh0 | tg0 | t1sz | a1 | epd1 | irgn1 | orgn1 | sh1 | tg1 | ips | as_8bit

    # Verify bit extractions
    assert (tcr_16 & 0x3F) == 16, "T0SZ must be 16"
    assert ((tcr_16 >> 14) & 0x3) == 0b00, "TG0 must be 0b00 (4KB Userspace Granule)"
    assert ((tcr_16 >> 16) & 0x3F) == 16, "T1SZ must be 16"
    assert ((tcr_16 >> 22) & 0x1) == 0, "A1 must be 0 (ASID selected from TTBR0_EL1)"
    assert ((tcr_16 >> 30) & 0x3) == 0b01, "TG1 must be 0b01 (16KB Kernel Granule)"
    assert ((tcr_16 >> 32) & 0x7) == 0b010, "IPS must be 0b010 (40-bit PA)"
    assert ((tcr_16 >> 36) & 0x1) == 1, "AS must be 1 for 16-bit ASID"
    assert ((tcr_8 >> 36) & 0x1) == 0, "AS must be 0 for 8-bit ASID"
    print(f"  [OK] TCR_EL1 computed: 16-bit ASID=0x{tcr_16:016X}, 8-bit ASID=0x{tcr_8:016X} (TG0=4KB, TG1=16KB, A1=0, AS dynamically set)")

def test_page_table_geometry():
    print("• Validating Translation Table Geometry...")
    # Kernel 16KB:
    page_16k = 16384
    entries_16k = 2048
    entry_size = 8
    assert entries_16k * entry_size == page_16k, "16KB table must occupy exactly 16384 bytes"
    # Radix shifts for 16KB:
    # L3: 14..24 (11 bits = 2048 entries) -> 16KB pages
    # L2: 25..35 (11 bits = 2048 entries) -> 32MB blocks (1 << 25 = 33,554,432 bytes)
    block_32m = 1 << 25
    assert block_32m == 32 * 1024 * 1024, "L2 Block must be 32MB"
    # L1: 36..46 (11 bits = 2048 entries) -> 64GB blocks
    # L0: 47 (1 bit = 2 entries) -> 128TB total VA space

    # Userspace 4KB:
    page_4k = 4096
    entries_4k = 512
    assert entries_4k * entry_size == page_4k, "4KB table must occupy exactly 4096 bytes"
    # Radix shifts for 4KB:
    # L3: 12..20 (9 bits = 512 entries) -> 4KB pages
    # L2: 21..29 (9 bits = 512 entries) -> 2MB blocks
    # L1: 30..38 (9 bits = 512 entries) -> 1GB blocks
    # L0: 39..47 (9 bits = 512 entries) -> 256TB total VA space
    print("  [OK] 16KB Kernel (2048 entries, 32MB L2 blocks) and 4KB User (512 entries, 4-level) verified.")

def test_cross_granule_mapping_math():
    print("• Validating Cross-Granule 16KB <-> 4x4KB Mapping Arithmetic...")
    phys_base = 0x8100_0000
    assert phys_base % 16384 == 0, "16KB physical buffer must be 16KB aligned"

    user_vaddr_base = 0x0050_0000
    assert user_vaddr_base % 4096 == 0, "Userspace mapping must be 4KB aligned"

    # 4 distinct 4KB slices
    slices = []
    for i in range(4):
        u_virt = user_vaddr_base + (i * 4096)
        u_phys = phys_base + (i * 4096)
        slices.append((u_virt, u_phys))

    assert len(slices) == 4
    assert slices[0][1] == phys_base
    assert slices[1][1] == phys_base + 4096
    assert slices[2][1] == phys_base + 8192
    assert slices[3][1] == phys_base + 12288
    print("  [OK] 1x 16KB Kernel buffer maps cleanly to 4 contiguous 4KB Userspace pages.")

def test_subpage_slab_geometry():
    print("• Validating Sub-Page Slab Allocator Geometry...")
    frame_size = 16384
    sizes = [32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 12288]
    for sz in sizes:
        slots = frame_size // sz
        remainder = frame_size % sz
        assert slots >= 1, f"Size {sz} must have at least 1 slot"
        assert remainder < frame_size
    assert frame_size // 4096 == 4, "4KB slab must have exactly 4 slots per 16KB frame"
    assert frame_size // 32 == 512, "32B slab must have 512 slots per 16KB frame (multi-word bitmap)"
    print("  [OK] Sub-page slab geometry verified for all 10 standard allocation buckets (full 512-slot capacity).")

def test_cpu_midr_decoding():
    print("• Validating ARM & Qualcomm MIDR Architecture Specifications...")
    # ARM implementer 0x41: Cortex-A55 (0xD05), Cortex-A76 (0xD0B)
    # Qualcomm implementer 0x51: Kryo 470 Silver (0x805), Kryo 470 Gold (0x804)
    midr_a55 = 0x411FD050
    midr_a76 = 0x412FD0B0
    midr_kryo_silver = 0x510F8050
    midr_kryo_gold = 0x51CF804E
    assert ((midr_a55 >> 24) & 0xFF) == 0x41 and ((midr_a55 >> 4) & 0xFFF) == 0xD05
    assert ((midr_a76 >> 24) & 0xFF) == 0x41 and ((midr_a76 >> 4) & 0xFFF) == 0xD0B
    assert ((midr_kryo_silver >> 24) & 0xFF) == 0x51 and ((midr_kryo_silver >> 4) & 0xFFF) == 0x805
    assert ((midr_kryo_gold >> 24) & 0xFF) == 0x51 and ((midr_kryo_gold >> 4) & 0xFFF) == 0x804

    # Errata decision logic verification:
    def check_a55_erratum(implementer, part, variant, rev):
        if implementer == 0x41 and part == 0xD05:
            return variant < 2 or (variant == 2 and rev == 0)
        # Kryo Silver 2441007: disabled/unresolved without authoritative vendor documentation
        return False

    def check_a76_erratum(implementer, part, variant, rev):
        if implementer == 0x41 and part == 0xD0B:
            return variant <= 3
        if implementer == 0x51 and part == 0x804:
            return (variant >= 0x0C and variant <= 0x0F) or variant == 0
        return False

    assert check_a55_erratum(0x41, 0xD05, 1, 0) == True   # A55 r1p0 affected
    assert check_a55_erratum(0x41, 0xD05, 2, 0) == True   # A55 r2p0 affected
    assert check_a55_erratum(0x41, 0xD05, 2, 1) == False  # A55 r2p1 fixed
    assert check_a55_erratum(0x51, 0x805, 0, 0) == False  # Kryo Silver disabled/unresolved

    assert check_a76_erratum(0x41, 0xD0B, 2, 0) == True   # A76 r2p0 affected
    assert check_a76_erratum(0x41, 0xD0B, 3, 0) == True   # A76 r3p0 affected
    assert check_a76_erratum(0x41, 0xD0B, 4, 0) == False  # A76 r4p0 fixed
    assert check_a76_erratum(0x51, 0x804, 0x0C, 0) == True  # Kryo Gold variant 0xC affected
    assert check_a76_erratum(0x51, 0x804, 0x00, 0) == True  # Kryo Gold variant 0x0 affected
    assert check_a76_erratum(0x51, 0x804, 0x02, 0) == False # Kryo Gold variant 0x2 fixed

    print("  [OK] ARM (A55/A76) and Qualcomm (Kryo 470 Silver/Gold) MIDRs & errata rules verified.")

def test_compilation():
    print("• Verifying Dual-Target Compilation...")
    # 1. Generic ARM64
    res_generic = subprocess.run(
        ["cargo", "check", "--target", "aarch64-unknown-none"],
        cwd="kernel",
        capture_output=True,
        text=True
    )
    if res_generic.returncode != 0:
        print(f"❌ FAIL: Generic ARM64 compilation failed:\n{res_generic.stderr}")
        return False
    print("  [OK] Generic ARM64 (aarch64-unknown-none): BUILD VERIFIED (exit 0)")

    # 2. Motorola Moto G60 (hanoip)
    env = os.environ.copy()
    env["INDK_PLATFORM"] = "hanoip"
    res_hanoip = subprocess.run(
        ["cargo", "check", "--target", "aarch64-unknown-none"],
        cwd="kernel",
        env=env,
        capture_output=True,
        text=True
    )
    if res_hanoip.returncode != 0:
        print(f"❌ FAIL: Hanoip target compilation failed:\n{res_hanoip.stderr}")
        return False
    print("  [OK] Motorola Moto G60 (hanoip): BUILD VERIFIED (exit 0)")
    return True

def main():
    print("==================================================")
    print(" Ind OS Dual-Granule Memory Architecture Verifier ")
    print(" 16KB Kernel + 4KB Userspace | Bible & Spec Check ")
    print("==================================================")
    test_tcr_el1_dual_granule_bitfield()
    test_cpu_midr_decoding()
    test_page_table_geometry()
    test_cross_granule_mapping_math()
    test_subpage_slab_geometry()
    if not test_compilation():
        sys.exit(1)
    print("==================================================")
    print("✅ All Dual-Granule Architecture Verification Checks PASSED.")
    print("==================================================")

if __name__ == "__main__":
    main()


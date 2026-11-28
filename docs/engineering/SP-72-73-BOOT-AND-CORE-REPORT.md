# IndOS SP-72 & SP-73 — Boot-Chain Proof & Hardware Kernel Core Reconciliation

**Target Hardware:** Motorola Moto G60 4G (`hanoip` / Qualcomm SM7150)  
**Repository:** `/Users/dhan/IndOS`  
**Specifications:** [boot-chain-proof-spec.md](file:///Users/dhan/IndOS/docs/architecture/boot-chain-proof-spec.md), [hardware-kernel-core-spec.md](file:///Users/dhan/IndOS/docs/architecture/hardware-kernel-core-spec.md)

---

## 1. SP-72 Reconciliation (`INV-BOOT-001..003`, `REQ-PERF-107`)

1. **Image Packaging & Entry Header (`INV-BOOT-001`):**
   - [boot.s](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s) embeds the 64-byte ARM64 header (`text_offset = 0x80000`, `flags = 0x0c` selecting 16 KB kernel granule + LE, magic `"ARM\x64"` at offset `0x38`).
   - [tools/package_boot_image.py](file:///Users/dhan/IndOS/tools/package_boot_image.py) packages `target/indos-hanoip-boot.img` with `ANDROID!` header, `QUALCOMM_PAGE_SIZE = 4096`, `KERNEL_ADDR = 0x8008_0000`, `DTB_ADDR = 0x81F0_0000`, and DRAM geometry validation (`SM7150_DRAM_BASE = 0x8000_0000`, kernel reserve + 1 MB guard band).
2. **Unlocked AVB 2.0 RAM Boot & Non-Destructive Fallback (`INV-BOOT-002`, `INV-BOOT-003`):**
   - Physically demonstrated across `SP-70A -> SP-71D` on Moto G60 `ZD2225QGHM` using RAM-only `fastboot boot target/indos-hanoip-boot.img` with zero writes to device flash/partitions.
3. **Cold-Boot Timestamping & Runtime Self-Check (`REQ-PERF-107`):**
   - `_start` (`boot.s`) captures entry `CNTPCT_EL0` (`x23 -> INDK_ENTRY_CNTPCT_EL0`) before EL check/BSS clear and hands off to [kernel/src/hal/platform/hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip.rs) `verify_sp72_boot_chain()`, validating header fields, NS-EL1 execution state, DTB `0xd00dfeed`, and cold-boot-to-interactive latency (`< 2_000_000 us`).

---

## 2. SP-73 Reconciliation (`INV-CORE-HW-001..003`)

1. **GENI UART Topology Discovery & Safe Telemetry (`INV-CORE-HW-001`):**
   - Live Moto G60 runtime DTB reports **`qcom,qup_uart@0x88c000`** (`qupv3_se3_4uart`, Wrap0 SE3, IRQ `0x25c`) as `status = "ok"`, while `qcom,qup_uart@0xa88000` (`qupv3_se8_2uart`, Wrap1 SE8) is `status = "disabled"` in the production runtime DT.
   - [verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs) maps `0x0088_C000` (`16 KB`, `DEVICE_MMIO`), and `verify_sp73_kernel_core()` checks GCC Wrap0 clock branch status (`0x0015_200C`, `0x0011_7004/008/3C0`) prior to any read of `GENI_FW_REVISION_RO` (`+0x0068`) or `SE_HW_PARAM_0` (`+0x0E24`), avoiding unclocked bus hangs while `simplefb` serves as active visual console.
2. **PDC / GICv3 & Timer Integration (`INV-CORE-HW-002`):**
   - `HanoipIrqController` and `HanoipMmio` in [hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip.rs) now route through real TTBR1 `PHYS_DIRECT_MAP` MMIO and `drivers::gicv3` rather than no-op stubs.
   - Live GICv3 Non-secure Group 1 + `100 Hz` `PPI=18` timer delivery is verified in [SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md).
3. **DTB DRAM Discovery (`INV-CORE-HW-003`):**
   - Verified `6,692 MB` physical DRAM discovered from bootloader DTB with allocator bounded cleanly to `256 MB` (`0x8000_0000..0x9000_0000`) and all static/dynamic reserved regions excluded.

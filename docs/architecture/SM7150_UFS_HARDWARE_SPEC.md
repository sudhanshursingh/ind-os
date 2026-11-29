# Qualcomm SM7150 / Moto G60 (`hanoip`) Native UFS Hardware Specification (`SP-74` / `SP-75`)

> **Safety & Write-Protection Governance (`Rule N-06` / `INV-UFS-JRN-003`):**
> This specification governs IndOS's native UFS transport (`kernel/src/drivers/ufshci.rs`) and SM7150 platform binding (`kernel/src/hal/platform/ufs_hanoip.rs`). While physical flash writes, erases, and repartitioning remain **strictly blocked** by `UfsReadOnlyWriteGuard` and SCSI opcode allow-lists during bring-up, all DT-verified controller registers, clocks, resets, DMA coherence, UPIU/UTRD queues, and read-only LUN/GPT verification paths are grounded here directly from `tools/hanoip_assets/hanoip.dts`, `tools/hanoip_assets/linux_ref/gcc-sm7150.c`, and `stock_dump/dmesg_clean.txt`.

---

## 1. Verified Hardware Topology (`hanoip` / Motorola Moto G60)

| Component | Verified Value | Source / Constraint |
|---|---|---|
| Host Controller Node | `/soc/ufshc@1d84000` (`compatible = "qcom,ufshc"`) | `tools/hanoip_assets/hanoip.dts` |
| `ufs_mem` Aperture | `0x01D8_4000`, size `0x3000` | Mapped 16 KiB `DEVICE_MMIO` (`0x01D8_4000..0x01D9_8000`) |
| `ufs_ice` Aperture | `0x01D9_0000`, size `0x8000` | Mapped `DEVICE_MMIO`; inline crypto engine disabled by default |
| UFS QMP PHY | `/soc/ufsphy_mem@1d87000`, `0x01D8_7000`, size `0x0DDC` | `compatible = "qcom,qmp-v3-ufs-phy"`, 1 TX / 1 RX lane |
| Interrupt | GICv3 SPI `265` (`0x109`) → INTID `297`, Edge-triggered | Poll-capable via `HCS`/`IS`; SPI routing helper reserved in `gicv3` |
| DMA Coherency & IOMMU | Non-coherent (no `dma-coherent`), 1:1 PA (no `iommus`) | Mandatory `dsb sy` + `dc civac` on all TX/RX descriptors & buffers |
| Physical Device | `SKhynix H9HQ15AECMBDAR` (128 GB), HS-G3 Rate-B 1-lane, `4096 B` LBA | `stock_dump/dmesg_clean.txt` (`LBA = 4096 B`, matching `BLOCK_SIZE`) |

---

## 2. Clock, Power Domain (`GDSC`), Reset (`BCR` / `TLMM`), and Regulator Topology

### 2.1 GCC Offsets (`SM7150_GCC_BASE = 0x0010_0000`)

| Register | Offset | Physical Address | Mapped Page | Role |
|---|---|---|---|---|
| `GCC_UFS_PHY_BCR` | `0x77000` | `0x0017_7000` | `0x0017_4000` | Subsystem block reset |
| `GCC_UFS_PHY_GDSCR` | `0x77004` | `0x0017_7004` | `0x0017_4000` | Power domain (`PWR_ON` bit `31`, `HW_CONTROL` bit `1`) |
| `GCC_UFS_PHY_AHB_CBCR` | `0x77014` | `0x0017_7014` | `0x0017_4000` | Controller AHB register interface clock (`CLK_EN` bit 0, `!CLK_OFF` bit 31) |
| `GCC_UFS_PHY_TX_SYMBOL_0_CBCR` | `0x77018` | `0x0017_7018` | `0x0017_4000` | PHY TX symbol clock |
| `GCC_UFS_PHY_RX_SYMBOL_0_CBCR` | `0x7701C` | `0x0017_701C` | `0x0017_4000` | PHY RX symbol clock |
| `GCC_UFS_PHY_AXI_CMD_RCGR` | `0x77020` | `0x0017_7020` | `0x0017_4000` | AXI DMA clock root generator |
| `GCC_UFS_PHY_AXI_CBCR` | `0x77038` | `0x0017_7038` | `0x0017_4000` | AXI master DMA branch clock |
| `GCC_UFS_PHY_ICE_CORE_CMD_RCGR` | `0x77048` | `0x0017_7048` | `0x0017_4000` | ICE clock root generator |
| `GCC_UFS_PHY_UNIPRO_CORE_CMD_RCGR` | `0x77060` | `0x0017_7060` | `0x0017_4000` | UniPro link clock root generator |
| `GCC_UFS_PHY_UNIPRO_CORE_CBCR` | `0x7708C` | `0x0017_708C` | `0x0017_4000` | UniPro link core clock |
| `GCC_UFS_PHY_ICE_CORE_CBCR` | `0x77090` | `0x0017_7090` | `0x0017_4000` | Inline crypto core clock |
| `GCC_UFS_PHY_PHY_AUX_CBCR` | `0x77094` | `0x0017_7094` | `0x0017_4000` | QMP PHY auxiliary clock |
| `GCC_UFS_PHY_PHY_AUX_CMD_RCGR` | `0x77098` | `0x0017_7098` | `0x0017_4000` | PHY aux root generator |
| `GCC_AGGRE_UFS_PHY_AXI_CBCR` | `0x82024` | `0x0018_2024` | `0x0018_0000` | Aggregator NOC AXI bridge clock |
| `GCC_UFS_MEM_CLKREF_CBCR` | `0x8C000` | `0x0018_C000` | `0x0018_C000` | 19.2 MHz reference clock gate |

### 2.2 TLMM Reset Pin & Power Rails

- **TLMM Device Reset (`ufs_reset`, GPIO 119):** `CTL = 0x0349_F000`, `INOUT = 0x0349_F004` (inside `0x0340_0000..0x03A0_0000` mapped TLMM region).
- **Power Regulators (`vcc`, `vccq2`, `vdda-phy`, `vdda-pll`):** Left active by ABL in RAM-booted handoff; base `hanoip.dts` delegates RPMh voting to `apps_rsc @ 0x1822_0000` + `cmd_db @ 0x0C3F_000C`. **Never** toggle clocks or issue resets blindly when `GDSCR.PWR_ON == 0` without first verifying rail power state.

---

## 3. Non-Destructive Bring-Up & Read-Only Transport Sequence

1. **MMIO Aperture Verification:** Confirm `DTB` node `ufshc@1d84000` (`status == "okay"`), map `0x0017_4000`, `0x0018_0000`, `0x0018_C000`, and `0x01D8_4000..0x01D9_8000` in TTBR1 `DEVICE_MMIO` (`PXN | UXN`).
2. **Clock & Power Gate Health Check:** Verify `GDSCR.PWR_ON == 1` and active `CLK_ENABLE && !CLK_OFF` across `AHB`, `AXI`, `UNIPRO`, `AUX`, `AGGRE_AXI`, and `CLKREF` before touching `0x01D8_4000` (preventing unclocked bus hangs).
3. **Host Controller Enable & Capabilities (`UFSHCI v2.1+`):** Read `CAP` (transfer/TM slot counts, 64-bit DMA support), `VER`, `HCS` (`DP`, `UTRLRDY`, `UTMRLRDY`, `UCRDY`). Do **not** assert `BCR` reset on active ABL-initialized sessions during passive bring-up probes.
4. **Transfer & Task Management List Binding (`UTRLBA`/`UTMRLBA`):** Program 1 KiB-aligned `UTRL` and `UTMRL` DMA descriptor rings in non-coherent `FRAME_ALLOCATOR` DMA RAM (`dsb sy` + `dc civac`).
5. **UIC / Query / SCSI Read-Only Verification:**
   - Send `DME_GET` (gear/lanes) / `NOP OUT` -> verify `OCS == 0` (`NOP IN`).
   - Issue `SCSI INQUIRY (0x12)`, `TEST UNIT READY (0x00)`, `READ CAPACITY (10/16)`, and `READ (10)` on LBA 1 (`EFI PART` GPT header) to locate `userdata` / `indos_persist` safely.
6. **Hardware Safety Lock (`INV-UFS-JRN-003`):** All write/erase/format/attribute-write opcodes remain strictly rejected in both `ufshci.rs` and `UfsHanoipBlockDevice::write_block` until explicit GPT partition boundary selection and Founder persistence sign-off.

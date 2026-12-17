# IND OS — Physical Touchscreen Milestone Acceptance & Recovery Record

**Directive:** `INDOS-TOUCH-RESOLUTION-001` -> Preserved under `INDOS-UX-001` (Part A)  
**Target Device:** Motorola Moto G60 (`hanoip`, Qualcomm SM7150 / Snapdragon 732G, Fastboot Serial `ZD2225QGHM`)  
**Subsystem:** Ilitek `ILI7807S` TDDI Touchscreen (`PID 0x7807`), QUPv3 GENI SE6 SPI (`0x00A8_0000`), SM7150 TLMM GPIO 9 (`INT`) / GPIO 8 (`RST`)  
**Milestone Status:** **FOUNDER-ACCEPTED (2026-11-28)** — Physical touch operational in RAM-booted IndOS  
**Recovery Git Tag:** `indos-touchscreen-operational-2026-11-28`

---

## 1. Pre-Preservation Repository State

- **Base Git Commit (`HEAD` prior to preservation commit):** `6bb28e0e13d9f30bf409e270b9581809e3b84ecb` (`cleanup: remove synthetic gate auditors and quarantine obsolete firmware tests`, 2026-11-24)
- **Working-Tree Posture Captured into Preservation Commit:**
  - `43` modified tracked files from SP-70 through SP-79 (`Cargo.lock`, `Makefile`, `docs/DECISIONS/register.md`, `docs/architecture/*`, `docs/evidence/*`, `evidence/G8/manifest.json`, `kernel/src/**`, `tools/convert_fw.rs`, `userspace/ux/**`) plus the touchscreen bring-up fix (`kernel/src/hal/platform/geni_spi.rs`, `kernel/src/hal/platform/ilitek_tddi.rs`, `tools/convert_fw.rs`).
  - Untracked bring-up drivers and SP-70..SP-79 reports/harness files (`ci/check_perf_budget.py`, `docs/engineering/SP-70B..SP-76-79*.md`, `docs/evidence/SP-60..SP-69*.md`, `evidence/G8/*`, `evidence/SP-64..SP-69/*`, `kernel/src/drivers/gicv3.rs`, `kernel/src/hal/platform/display_panel.rs`, `kernel/src/hal/platform/geni_spi.rs`, `kernel/src/hal/platform/ilitek_tddi.rs`, `kernel/src/hal/platform/ufs_hanoip.rs`, `tools/emulator_ui_test.rs`, `tools/kernel_inventory.rs`).
  - Excluded from Git commit: host build/bytecode caches (`ci/__pycache__/`, `target/`) and stray workspace scratch assets.
  - Note: Repository `.gitignore` ignores `*.bin`, `*.dtb`, `*.img`, and `target/`. Therefore, all known-good binary artifacts for this milestone are explicitly preserved and force-tracked under [evidence/touchscreen-operational-2026-11-28/](evidence/touchscreen-operational-2026-11-28/).

---

## 2. Full Cryptographic Hashes (Complete SHA-256)

### Accepted Milestone Build & Firmware Artifacts (`evidence/touchscreen-operational-2026-11-28/`)

| Artifact | Size (Bytes) | Full SHA-256 |
|---|---:|---|
| `target/indos-hanoip-boot.img` | 937,984 | `755e357f65ccdadc9d136cca74af62ab5c662097cb56dd8e830252e73aa3d9e3` |
| `target/indk-hanoip.bin` | 589,824 | `3ca76af3211139c9c7033f55e2c2ccb6bc8f29e6c8e8b1bc65c480296203cca8` |
| `target/indos-hanoip-boot-v3.img` | 593,920 | `c1a9c27513720dd337cda05283de6d501ac86d5bb8e301869a7bbd5b89840ca0` |
| `tools/hanoip_assets/FW_ILITEK_TDDI_TM.bin` | 358,761 | `2be3ce9836bfe1ff90a32ad7b081389c0126cac47a0b058c8ecf3446248335e7` |
| `tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin` | 127,584 | `3c73387bf55df9802f191880c4b702248bb4845f70c43dfe4e449ab5c65e8185` |
| `tools/hanoip_assets/hanoip.dtb` | 343,054 | `e22b4dbf87da80cea78ce5ef435a6d8769244802428d73c35312967462b39f0e` |

### Preserved Touchscreen Driver & Tooling Sources

| File | Full SHA-256 |
|---|---|
| `tools/convert_fw.rs` | `475bd1efbbc19ee5588dc44299d1fa3b7b79eee64a9af1a40ad5a07819ea60ad` |
| `kernel/src/hal/platform/geni_spi.rs` | `15320baec43af609168f7ba0b8fe7693dca97fee931fed4b076822082dda237b` |
| `kernel/src/hal/platform/ilitek_tddi.rs` | `48505431b577132d5537564c8037ec9b9e2afafc68632e35ae9a3cac6381fa5d` |
| `kernel/src/hal/platform/touch_controller_core.rs` | `dcf40d8fd415e2bdecf23fe437b0c4ca52f328eefb14f3ed8f2a3784e0fbca5e` |
| `kernel/src/hal/platform/hanoip_display.rs` | `d809e9b3197d663829a68008af8ff6bbd85f9c65ad5e954c3135498240c886d1` |

### Prior Diagnostic Baseline References (Preserved in `target/` & `sp80c3_sp80c5_snapshots/`)

| Baseline Artifact | Size (Bytes) | Full SHA-256 |
|---|---:|---|
| `target/indk-hanoip-sp80c3.bin` | 589,824 | `f798d549d03ebc6e6f6e491239dbd768cb4540ab711ed1d1114cfb93a92598cf` |
| `target/indos-hanoip-sp80c3.img` | 937,984 | `8c526b66afcc212b472852371bdc6ea2bf526cd7b3dd868d0672341d9f8cfa07` |
| `target/indos-hanoip-sp80c5.img` | 937,984 | `3b008f4a319d7c366cde2312a8e33ab714f6e3c3add8ad3d57f0a2f79f556b86` |
| Pre-fix `FW_ILITEK_TDDI_TM_BLOCKED.sp80c3.bin` | 127,584 | `af8866b0365ddfecd9287b2026fb58cd03dc50243832e2dbd3e4043882ab496a` |
| Pre-fix `tools/convert_fw.rs` | — | `e25d18ac27f62500de09e95360108ac6924aa821a6db81354f4154c54b4fbf11` |
| Pre-fix `geni_spi.rs` (`SP-80C-5`) | — | `0090ebb84e33c1d0cabadd8c6d064fd826784673c20b9e2001d26a781d6369fd` |
| Pre-fix `ilitek_tddi.rs` (`SP-80C-3`/`5`) | — | `08329dcfc49621b3a5e2676ac385db7aa12d0ff92383e9a7ef8cc20bedbc2621` |

---

## 3. Root Cause Established & Proven Fix

### Root Cause: Unapplied Tag `0xB0` DLM Relocation & Skipped Operational Blocks
In the stock Moto G60 Intel HEX firmware (`tools/hanoip_assets/FW_ILITEK_TDDI_TM.bin`, verified against disassembled stock kernel `ilitek_tddi_fw_hex_convert` and `ilitek_tddi_fw_iram_upgrade`), two record types govern memory layout:
- Record type `0xAF` defines the source HEX address spans (`0x000000..0x013FFF` Block 1 AP, `0x01D000..0x01EFFF` Block 2 DATA, `0x01F000..0x01F1FF` Block 3 TUNING, `0x014000..0x01CFFF` Block 5 MP).
- Record type `0xB0` relocates DLM blocks to their true hardware target addresses:
  - `:040000B002087002D0` -> Block 2 (`DATA`) destination **`0x020870`**
  - `:040000B002067003D1` -> Block 3 (`TUNING`) destination **`0x020670`**

Previously, `tools/convert_fw.rs` treated Tag `0xB0` as an informative no-op, placing Block 2 (`0x01D000`) and Block 3 (`0x01F000`) at raw HEX offsets that aliased onto Block 1 SRAM (`0x011000..0x0131FF`). `SP-80C-2` subsequently filtered out `block_id != 1` in `ilitek_tddi.rs`, leaving DLM (`DATA` and `TUNING`) unprogrammed so AP firmware stalled at `0xF3 -> 0x40` and pulsed INT at ~94 Hz.

### Implemented Operational Firmware & Hardware Path
1. **`tools/convert_fw.rs`**: Implemented Tag `0xB0` parsing and target-address relocation (`MemoryBlockDescriptor::target_addr`), non-overlapping checks on both HEX and target spans, and regenerated `FW_ILITEK_TDDI_TM_BLOCKED.bin` (`127,584` B):
   - **Block 1 (`AP`, `block_id = 1`)**: `0x000000..0x013FFF` (`81,920` B), CRC-32/MPEG-2 `0xFEA9BCBD` (loaded)
   - **Block 2 (`DATA`, `block_id = 2`)**: `0x020870..0x02286F` (`8,192` B), CRC-32/MPEG-2 `0xCA3E7527` (loaded)
   - **Block 3 (`TUNING`, `block_id = 3`)**: `0x020670..0x02086F` (`512` B), CRC-32/MPEG-2 `0x94D9C4DD` (loaded)
   - **Block 5 (`MP`, `block_id = 5`)**: `0x014000..0x01CFFF` (`36,864` B), CRC-32/MPEG-2 `0xE11B809C` (excluded in normal AP boot; test mode only)
   - **Total operational firmware loaded:** `90,624` bytes across `3` blocks.
2. **`kernel/src/hal/platform/ilitek_tddi.rs`**:
   - Uploads Blocks 1, 2, and 3 via `56`-byte ICE SPI writes (`[0x82, 0x25, addr_lo, addr_mid, addr_hi, data...]`).
   - Added stock hardware DMA1 CRC engine helper (`spi_calc_hw_dma_crc` over `0x07_2100..0x07_211C`, `0x04_1016..0x04_101C`, `0x04_8006`) verifying every block (`AP`, `DATA`, `TUNING`) against `crc32_mpeg2`, plus trailer verification (`0x013FFC`, `0x02286C`, `0x02086C`) and full `81,916`-byte Block 1 IRAM readback.
   - Enforces `PROCEED_PAST_CRC = false`, executes `0x04_0040 = 0xAE` code reset + `spi_ice_exit()` + PLL wakeup + `0xF3` poll (`25 x 20ms`) + `0x24`/`0x22`/`0x21` queries + `[0x01, 0x11, 0x00]`, `[0x01, 0x02, 0x01]`, `[0x01, 0x01, 0x01]`, `[0xF0, 0x00]` Demo mode + `0x5A` 43-byte touch acquisition.
3. **`kernel/src/hal/platform/geni_spi.rs`**:
   - Restored `SP-80C-3` known-good baseline for QUPv3 SE6 GENI FIFO SPI (`~2.4 MHz` TCXO, Mode 0, `CS_TOGGLE=0`, `FRAG=0`, 8-bit MSB-first 4-byte packing) and SM7150 TLMM GPIO 9 (`INTR_CFG = (3<<5)|(1<<4)|(3<<2)|(1<<1)|1 = 0x7F`, dual-edge + `INTR_RAW_STATUS_ENABLE`, active write-`0` clear on `INTR_STATUS` per verified stock `msm_gpio_irq_ack`).

---

## 4. Build, Automated Verification & Physical Device Acceptance

### Host Verification & Packaging (Run Prior to Boot Image Deploy)
- **Driver + Input Core Host Unit Suite (`rustc --edition 2021 --test`):** `8 passed; 0 failed` (`geni_spi`: `2`, `touch_controller_core`: `3`, `ilitek_tddi`: `3` including updated 4-block `test_real_blocked_firmware_and_crc32_mpeg2`).
- **UI Emulator Suite (`tools/emulator_ui_test.rs`):** `20 passed; 0 failed` (47/47 screen targets, pointer capture/drag/release/cancel, localization, themes, stroke rendering, simulator-vs-hardware isolation).
- **Compilation & Target Packaging (`make check && make kernel-hanoip`):** **PASS** (zero warnings/errors; DRAM geometry Rule N-06 validation passed: Kernel `589,824 B`, DTB `343,054 B`, `indos-hanoip-boot.img` `937,984 B`).
- **CI Harness & Performance Budget (`make test-harness && make perf-check`):** **PASS** (`perf_budget::tests` `3 passed; 0 failed; 127 filtered out`, zero-heap static compositor scan passed, `ux` `aarch64-unknown-none` check clean).

### Physical Hardware Acceptance (`ZD2225QGHM`)
- **Deployment Command:** `fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img` (`Sending 'boot.img' (916 KB) OKAY [0.022s]`, `Booting OKAY [10.386s]`, RAM-only boot modifying zero device partitions).
- **Physical Outcome:** Moto G60 booted IndOS directly in RAM; hardware DMA1 CRC verification passed for operational firmware blocks (`PROCEED_PAST_CRC = false` enforces halt on mismatch), controller entered Demo operational mode, and physical finger touch was confirmed operational on the device by the founder (`"we have great news, we have a working touch"`, milestone formally accepted under `INDOS-UX-001`).

### Known Deferred Housekeeping Items & Limitations
1. **Stale Diagnostic Label (`hanoip_display.rs:1464`):** `Hardware Diagnostics` displays the pre-rebuild literal `"SHA:AF8866B0"` rather than the regenerated firmware/image identifier (`3C73387B` / `755E357F`). Deliberately deferred out of this frozen hardware commit so the tagged binary remains bit-for-bit identical to the founder-verified boot image; scheduled for correction as a non-driver UI fix under `UX-01`.
2. **GPIO 9 Trigger Mode (`geni_spi.rs:385`):** Uses the working `SP-80C-3` dual-edge TLMM `INTR_CFG` (`0x7F`) rather than the stock kernel's falling-edge `0x7B`. Frozen per `INDOS-UX-001` Part A; must not be altered without measured interrupt-rate evidence tested against this recovery tag.
3. **Observability Limitation During Boot:** IndOS currently has no active runtime UART, ADB, or USB gadget serial readback channel on `hanoip`; exact numeric telemetry (`RX24/RX22/RX21`, `F3`, idle `EDGES`) resides on the local display framebuffer during boot and was not independently read back over host USB.

---

## 5. Freeze Rules (`INDOS-UX-001` Part A)

Unless a physical regression or demonstrated hardware defect is proven with measurements against recovery tag `indos-touchscreen-operational-2026-11-28`, **do not modify**:
- `kernel/src/hal/platform/geni_spi.rs`
- `kernel/src/hal/platform/ilitek_tddi.rs`
- `kernel/src/hal/platform/touch_controller_core.rs`
- Touch coordinate transformation and capacitive pointer dispatch logic
- Firmware conversion and Tag `0xB0` DLM relocation logic (`tools/convert_fw.rs`)
- Working GPIO 9 TLMM interrupt configuration (`0x7F` dual-edge)

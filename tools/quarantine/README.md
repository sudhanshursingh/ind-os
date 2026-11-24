# Tools Quarantine Directory

**Document ID:** INDOS-TOOLS-QUARANTINE-001
**Created Date:** 2026-11-24
**Authority:** Founder Decision 8 (`UNKNOWN_AND_FOUNDER_DECISIONS.md`)

---

## 1. Purpose of This Directory

This directory isolates orphaned, broken, or unlinked test and tooling code that contains valuable domain logic (such as firmware verification, CRC calculation, and packet packing algorithms) but currently fails compilation due to purged upstream dependencies.

Rather than silently discarding this code, files are quarantined here for preservation and future reference.

---

## 2. Quarantined Assets

### `tools/quarantine/test_firmware.rs`
* **Original Location:** `tools/test_firmware.rs` (121,399 bytes, 2,540 lines)
* **Date Quarantined:** 2026-11-24
* **Useful Technical Content:**
  - Pure Rust Intel HEX parsing and memory block reconstruction.
  - Hardware-compliant MPEG-2 CRC-32 verification algorithms (`Poly: 0x04C11DB7`, `Init: 0xFFFFFFFF`).
  - Ilitek ILI7807S ICE mode SPI command packing (`SPI_WRITE_CMD`, `SPI_READ_CMD`, `ICE_WRITE_MEM_CMD`).
  - Touch firmware payload validation across AP, Data, and Tuning memory regions.
* **Missing Dependencies:**
  ```rust
  #[path = "../kernel/src/hal/touch/ilitek_crc.rs"]
  mod ilitek_crc;

  #[path = "../kernel/src/hal/touch/ilitek_firmware.rs"]
  mod ilitek_firmware;

  #[path = "../kernel/src/hal/touch/ilitek_iram_loader.rs"]
  mod ilitek_iram_loader;
  ```
  These files were purged from `kernel/src/hal/touch/` in commit `efe308b31` during the mock driver removal.
* **Conditions for Restoration:**
  - This file should remain quarantined until genuine userspace or kernel touch controller drivers are reconstituted.
  - When a genuine touch driver is implemented, the test cases in this file should be updated to point to the new driver API and relocated to `userspace/testsuite/` or `tools/`.

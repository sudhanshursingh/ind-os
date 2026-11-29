# Ind OS Moto G60 (`hanoip`) Persistent Boot & Storage Deployment Plan

**Document ID:** `INDOS-HANOIP-PERSIST-PLAN-01`  
**Status:** P0 Architecture & Artifacts Prepared — Physical UFS Writes **NOT AUTHORIZED** (Awaiting Explicit Founder Approval)  
**Target Device:** Motorola Moto G60 (`hanoip`, `XT2135-2`, Qualcomm Snapdragon 732G / `SM7150`, serial `ZD2225QGHM`)

---

## 1. Established Boot Chain & Partition Architecture

Empirically observed from live fastboot telemetry and stock firmware headers on `hanoip`:

- **SoC / Bootloader:** `MBM-3.0-hanoip_retail-5c4fc6ac453-230421` (`ABL`), `securestate: flashing_unlocked`, `verity-state: disabled (0)` (`Orange` verified boot state).
- **Storage Hardware:** `128 GB SK hynix H9HQ15AECMBDAR` UFS 2.1 (`ufshc@1d84000`, 6 SCSI LUNs `sda`..`sdf`).
- **A/B Slot State (Stock Protected on Slot B):**
  - `current-slot: b`, `slot-successful:_b: yes` (Stock / PixelBuilds Android + `super` dynamic partitions intact).
  - `slot-successful:_a: no` (Inactive Slot A: safe staging target once explicitly authorized).
  - `ro.product.ab_ota_partitions`: `boot, dtbo, product, system, system_ext, vbmeta, vbmeta_system, vendor, vendor_boot`.
  - `partition-size:boot_a` = `0x04000000` (`64 MiB`), `partition-size:boot_b` = `0x04000000` (`64 MiB`).

### Paired Boot Image Formats

| Mode | Container | Target Partition(s) | Layout Details |
|---|---|---|---|
| **USB RAM Test** (`fastboot boot`) | Android Boot Header v2 | RAM buffer (zero flash writes) | Standalone `indos-hanoip-boot.img` embedding `indk-hanoip.bin` (`0x8008_0000`) + `hanoip.dtb` (`0x81F0_0000`), empty ramdisk (`0 B`). Proven booting on physical silicon. |
| **Persistent Flash Install (Primary / Native)** | Android Boot Header v3 + `VNDRBOOT` v3 | `boot_a` + `vendor_boot_a` (Inactive Slot A) | `boot_a`: `indos-hanoip-boot-v3.img` (Header v3, pure `indk-hanoip.bin` w/ 64-byte ARM64 header `ARM\x64`, `text_offset=0x80000`, 16 KiB granule flag `0x0c`). `vendor_boot_a`: `indos-hanoip-vendor_boot.img` (`VNDRBOOT` v3, `header_size=2112`, empty vendor ramdisk, `hanoip.dtb` `343,054 B` at `0x81F0_0000`). |
| **Persistent Flash Alternative (To Verify via Read-Only Probe First)** | Android Boot Header v2 | `boot_a` only | Stock `hanoip` flash uses Header v3 + `VNDRBOOT v3`. Before any flash command is authorized, verify `partition-size:vendor_boot_a` via read-only `fastboot getvar all`. |

---

## 2. Packaged Artifacts (`make kernel-hanoip`)

All images exclude stock Android ramdisk by default (`Rule N-06`) and pass the DRAM Geometry Safety Gate (`0x8000_0000..0x8800_0000`, 1 MiB guard band). *(Note: because IndK embeds `INDK_GIT_HASH`, rebuild with `make kernel-hanoip` and record `shasum -a 256` on the exact commit being deployed.)*

| Artifact | Path | Format | Target / Role |
|---|---|---|---|
| **Kernel Raw Binary** | `target/indk-hanoip.bin` | ARM64 Linux Image + 64B header (`0x8008_0000`) | Core IndK microkernel (`16 KiB` granule) |
| **Boot Image v2** | `target/indos-hanoip-boot.img` | `ANDROID!` Header v2 (embeds `hanoip.dtb` at `0x81F0_0000`) | USB RAM testing (`fastboot boot`) |
| **Boot Image v3** | `target/indos-hanoip-boot-v3.img` | `ANDROID!` Header v3 (kernel only) | Flash `boot_a` (Inactive Slot A) |
| **Vendor Boot v3** | `target/indos-hanoip-vendor_boot.img` | `VNDRBOOT` Header v3 (`header_size=2112`, empty vendor ramdisk + `hanoip.dtb`) | Flash `vendor_boot_a` (Inactive Slot A) |

---

## 3. Storage & App Persistence Boundary

- **QEMU Virtual Disk (Operational Now):** `VirtioMmioBlk` (`kernel/src/drivers/virtio_blk.rs`) + crash-recovered `IndFs` WAL + per-block `CRC32C` (`kernel/src/fs/{indfs,journal,fsck,persist}.rs`) persists `bootmeta.db`, `settings.db`, `calendar.db`, and `notes.db` across QEMU shutdowns and restarts.
- **Physical Moto G60 UFS Storage (`ufshc@1d84000`) & MicroSD (`sdhci@8804000`):**
  - Today, physical UFS flash writes remain **strictly prohibited** (`Rule N-06` / `INV-UFS-JRN-003`), so `IndosShellState` honestly reports `PersistencePosture::RamOnlyGuarded` on `hanoip` even if booted persistently from `boot_a`.
  - To enable physical app/data persistence across phone reboots after explicit authorization:
    1. **Low-risk removable option:** Implement an SDHC host driver on `sdhci@8804000` (`sdhc2`, microSD card slot) implementing `crate::fs::block::BlockDevice` — zero touch to internal Android/bootloader UFS partitions.
    2. **Internal UFS option:** Implement SM7150 UFS clock/GDSC + PHY bring-up + SCSI `READ(10)`/`WRITE(10)` + GPT parser bound strictly to a dedicated IndOS data partition (never `boot_b`, `vendor_boot_b`, `super`, `persist`, `modemst1/2`, or `xbl`/`abl`).

---

## 4. Risks & Mitigation

1. **Slot A Boot Failure / ABL Header Reject:** Flashing `boot_a` + `vendor_boot_a` never modifies Slot B (`boot_b`, `vendor_boot_b`, `dtbo_b`, `super`). If Slot A fails to hand off to IndK or exceeds ABL boot retries, the bootloader either drops to fastboot or rolls back to verified Slot B.
2. **AVB `vbmeta_a` Mismatch (Orange Unlocked):** Even though `securestate: flashing_unlocked` and `fastboot boot` boots unsigned v2 images today, `MBM-3.0` cold flash load may consult `vbmeta_a` footer verification if Slot A contains stale AVB hashtree metadata. Inspect `fastboot getvar all` first; only flash `vbmeta_a` with `--disable-verity --disable-verification` if explicitly approved and required.
3. **Header Load Offset Check in `VNDRBOOT v3`:** Stock PixelBuilds `vendor_boot.img` encoded offsets relative to `0x0000_0000` (`dtb_addr = 0x01f0_0000`), while `indos-hanoip-vendor_boot.img` encodes physical SM7150 addresses (`dtb_addr = 0x81f0_0000`, matching v2 `indos-hanoip-boot.img`). When authorized to test Slot A on hardware, verify DTB magic check (`INV-BOOT-003`) passes during first Slot A boot.
4. **Never Flash Active Slot B (`current-slot: b`):** `tools/flash_moto_g60.sh flash-inactive` explicitly aborts if inactive slot resolves to `b` and requires interactive `"yes"` confirmation.

---

## 5. Exact Future Flash & Recovery Workflow (DO NOT RUN WITHOUT EXPLICIT APPROVAL)

### Pre-Flight Read-Only Check (Safe Anytime in Fastboot)
```bash
fastboot -s ZD2225QGHM getvar all
```
Verify: `current-slot: b`, `slot-successful:_b: yes`, `securestate: flashing_unlocked`, and presence of `boot_a` and `vendor_boot_a`.

### Authorized Flash Execution (Slot A Only — Preserving Slot B)
1. Re-verify artifact SHA-256 sums match Section 2.
2. Flash Slot A via interactive confirmation:
   ```bash
   ./tools/flash_moto_g60.sh flash-inactive
   ```
   (Executes `fastboot flash boot_a target/indos-hanoip-boot-v3.img` and `fastboot flash vendor_boot_a target/indos-hanoip-vendor_boot.img`.)
3. Switch active slot to `a` and reboot:
   ```bash
   fastboot -s ZD2225QGHM --set-active=a
   fastboot -s ZD2225QGHM reboot
   ```

### Immediate Recovery Back to Existing Android (Slot B)
If Slot A hangs, black-screens, or needs restoring back to the existing Android OS:
1. Hold **Power + Volume Down** (or issue reboot to bootloader) to enter Fastboot mode.
2. Reactivate untouched Slot B:
   ```bash
   fastboot -s ZD2225QGHM --set-active=b
   fastboot -s ZD2225QGHM reboot
   ```
Stock Slot B (`boot_b`, `vendor_boot_b`, `super`, `userdata`) remains completely unmodified and boots immediately back into Android.

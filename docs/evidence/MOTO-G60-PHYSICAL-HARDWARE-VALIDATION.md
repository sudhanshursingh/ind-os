# IND OS — MOTO G60 PHYSICAL HARDWARE VALIDATION REPORT

**Target Platform:** Motorola Moto G60 (`hanoip`, Qualcomm SM7150 / Snapdragon 732G)  
**Device Serial Number:** `ZD2225QGHM`  
**Governing Standard:** Ind OS Development Bible v1.1.1.0 (§8.1, §19.2 Table 19.2, Gate G9, Rule N-06)  
**Validation Method:** Non-destructive RAM boot via `fastboot boot`  
**Boot Image:** `target/indos-hanoip-boot.img` (Android Boot Header v2)  
**Validation Date:** 2026-11-01  
**Validation Authority:** Explicit Founder Manual Acceptance  
**Validation Status:** **`physical_ram_boot_validation: PASSED`**  

---

## 1. Founder Acceptance Record

### 1A. Initial Kernel RAM Boot Acceptance (2026-11-01)

On 2026-11-01, following the non-destructive `fastboot boot` execution on the physical Motorola Moto G60 (`hanoip`), the Founder reviewed the hardware in person and formally recorded:

> *"The Ind OS kernel booted successfully on the physical Moto G60. The build is working correctly, and I manually verified the result. Physical RAM-boot validation is accepted as PASSED."*

| Field | Record |
|---|---|
| **Validation Entity** | Motorola Moto G60 (`hanoip`, SM7150 / Snapdragon 732G) |
| **Validation Mechanism** | Non-destructive `fastboot boot` into RAM |
| **Boot Image Deployed** | `target/indos-hanoip-boot.img` (SHA-256: `65d2759136683eefa749d3b284013fb37c1747f8e77d4690b6f99358d90df926`) |
| **Bootloader Response** | Image upload: `OKAY [0.399s]`, Boot command: `OKAY [10.371s]` |
| **Kernel Execution** | **Manually confirmed by Founder** |
| **Display Output** | **Manually confirmed by Founder** (Tianma FHD+ panel rendered active Ind Surface continuous splash and telemetry) |
| **Partition Writes** | **NONE** (Zero partitions written; stock Slot B remains 100% intact) |
| **Validation Authority** | Explicit Founder Manual Acceptance |
| **Formal Status** | **`physical_ram_boot_validation: PASSED`** |

### 1B. Dual-Granule MMU Diagnostic Hardware Acceptance (2026-11-01)

Following the non-destructive `fastboot boot` execution of the Dual-Granule MMU hardware diagnostic payload, the Founder manually observed the physical Moto G60 screen and formally recorded acceptance:

> *"The actual Moto G60 rendered the expected diagnostic screen and displayed `DIAGNOSIS STATUS: PASSED`. Physical MMU diagnostic validation: PASSED."*

| Field | Record |
|---|---|
| **Validation Entity** | Motorola Moto G60 (`hanoip`, Qualcomm SM7150 / Snapdragon 732G) |
| **Device Serial Number** | `ZD2225QGHM` |
| **Validation Mechanism** | Non-destructive `fastboot boot target/indos-hanoip-mmudiag.img` |
| **Diagnostic Image Deployed** | `target/indos-hanoip-mmudiag.img` |
| **Image SHA-256 Checksum** | `fcd1454b1adfadd6d9ee9c90780a555253460c6e6e10a3dba087090a7db4d453` |
| **Bootloader Handover** | `Sending 'boot.img' (17128 KB) OKAY [0.396s]`, `Booting OKAY [10.364s]` |
| **Physical Display Observation** | Expected hardware diagnostic HUD successfully rendered on physical AMOLED panel |
| **Displayed Status** | **`DIAGNOSIS STATUS: PASSED`** |
| **Kernel Translation Verification** | 16 KB Granule via `TTBR1_EL1` (32 MB L2 DRAM blocks + 16 KB pages) confirmed active |
| **User Translation Verification** | 4 KB Granule via `TTBR0_EL1` (2 MB L2 blocks + 4 KB pages) confirmed active |
| **MMU Activation State** | `SCTLR_EL1.M = 1` active on Qualcomm Kryo 470 silicon |
| **Partition Writes** | **NONE** (Zero bytes written to flash; persistent storage completely unmodified) |
| **Validation Authority** | Explicit Founder Manual Confirmation & Acceptance |
| **Formal Status** | **`physical_mmu_diagnostic_validation: PASSED`** |

### 1C. Operational Touchscreen & Experience Foundation (`UX-01`..`UX-05`) Founder Physical Acceptance (`2026-11-28`)

Following commit `29e34ad` (`indos-touchscreen-operational-2026-11-28` — `ILI7807S` 3-block `90,624 B` firmware load, Tag `0xB0` relocation, DMA1 CRC verification, and QUPv3 SE6 SPI + GPIO9 dual-edge touch) and Wave 2 UX commits (`f88cc90`, `d919a46`, `31a8c40`, `d500e22`, `c7bea5f`, reconciled at `eac541e`), the Founder manually exercised the system on physical Moto G60 hardware (`hanoip`) and confirmed:

> *"UX-02, UX-03, UX-04 and UX-05 have all been physically exercised on the actual Moto G60 (`hanoip`) and are working as expected."*

| Scope Verified | Empirical Record |
|---|---|
| **Physical Touchscreen (`SP-78`/`SP-79`)** | **HARDWARE VERIFIED & FOUNDER ACCEPTED** (`29e34ad` / [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](file:///Users/dhan/IndOS/INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md)) |
| **System Shell (`UX-01`)** | **IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED** (`f88cc90`) |
| **Notifications & Quick Controls (`UX-02`)** | **IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED** (`d919a46`) |
| **Integrity Settings & 2-Tap Consent (`UX-03`)** | **IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED** (`31a8c40`) |
| **App Lifecycle, Recents, Notes & Why (`UX-04`)** | **IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED** (`d500e22`) |
| **Magnifier (`100..400%`), Scale & Switch Parity (`UX-05`)** | **IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED** (`c7bea5f`) |
| **Explicit Non-Claims Preserved** | Does **NOT** establish hardware latency/FPS measurements (`G9.5` unstarted), UFS persistent settings (`INV-UFS-JRN-003`), kernel `AUDIT_LOG`/`CONSENT_BROKER` UI wiring (`DEBT-03`), live EL0 `aisd`, or `DEF-001` EL0 `uxd` isolation. |

---

## 2. Scope Boundaries & Explicit Non-Claims

In strict compliance with Directive §3, this acceptance is narrowly scoped to empirical proof of execution and display handover. The following boundaries are explicitly established:

### What Is Confirmed & Accepted:
1. **Bootloader Handover:** Motorola Qualcomm ABL bootloader successfully verified the v2 image header and transferred control to `_start` in `boot.s`.
2. **Kernel Execution:** IndK ARM64 microkernel executed cleanly in EL1 without CPU fault, watchdog timeout, or panic on Qualcomm Kryo 470 silicon.
3. **Display Output:** Continuous splash framebuffer memory aperture (`0x9c00_0000`) was successfully accessed and painted, with visual output verified on the physical screen.
4. **Non-Destructive Integrity:** Slot B stock operating system was completely preserved without partition writes.

### What Is NOT Claimed or Validated:
- **Full Peripheral Support:** Not validated.
- **Touchscreen Input:** Not validated (touch interrupt and I2C batch coordinate streaming remain subject to SP-79 / SP-111 validation).
- **Storage Driver Operation:** Not validated (UFS host controller and IndFS block storage driver remain unverified on hardware).
- **Wireless Subsystems:** Wi-Fi, Bluetooth, GPS, and Qualcomm modem/cellular baseband are not validated.
- **Audio Subsystems:** Not validated.
- **Power & Thermal Management:** Suspend/resume, deep sleep, PMIC rail control, and thermal governors are not validated.
- **Secure Boot:** AVB 2.0 verified boot chain was bypassed via `flashing_unlocked`.
- **Permanent Installation:** Flash-partition installation (`boot_a` / `boot_b`) and recovery routes were not executed.
- **Boot Chain Independence:** The embedded stock ramdisk and Android boot header container do not constitute proof of an independent native Ind OS bootloader.

---

## 3. Physical Device Hardware Ground Truth

Physical USB inspection and direct query via Qualcomm/Motorola Fastboot interface produced the following authoritative hardware ground truth:

```
(bootloader) product: hanoip
(bootloader) board: hanoip
(bootloader) sku: XT2135-2 (Motorola Moto G60 Indian Retail / retin)
(bootloader) serialno: ZD2225QGHM
(bootloader) hwrev: PVT (Production Validation Test)
(bootloader) cpu: SM7150 1.0 (Snapdragon 732G)
(bootloader) ram: 6GB SKHYNIX LP4x DIE=16Gb (6 GB LPDDR4X)
(bootloader) storage-type: UFS
(bootloader) ufs: 128GB SKhynix H9HQ15AECMBDAR (128 GB UFS 2.1)
(bootloader) primary-display: tm_ili7807s_fhd_vid (Tianma FHD+ ILI7807S panel)
(bootloader) securestate: flashing_unlocked (BOOTLOADER IS UNLOCKED)
(bootloader) verity-state: disabled (0)
(bootloader) iswarrantyvoid: yes
(bootloader) version-bootloader: MBM-3.0-hanoip_retail-5c4fc6ac453-230421
(bootloader) git:abl: MBM-3.0-hanoip_retail-5c4fc6ac453-230421
(bootloader) current-slot: b (Active stock ROM is Slot B)
(bootloader) slot-count: 2 (A/B partitioning)
(bootloader) slot-successful:_b: yes (Slot B verified bootable)
(bootloader) slot-successful:_a: no (Slot A inactive)
(bootloader) partition-size:boot_a: 0x0000000004000000 (64 MB)
(bootloader) partition-size:boot_b: 0x0000000004000000 (64 MB)
(bootloader) battery-voltage: 4298 mV
```

---

## 4. Platform Configuration: Physical Hardware vs. QEMU Virt

The Ind OS codebase maintains distinct architectural paths between generic QEMU and the physical Motorola SM7150 target:

| Architectural Property | Generic QEMU Target (`virt`) | Motorola Moto G60 (`hanoip`) |
|---|---|---|
| **Physical DRAM Base** | `0x4000_0000` | `0x8000_0000` |
| **Kernel Link Base** | `0x4008_0000` ([`linker.ld`](file:///Users/dhan/IndOS/kernel/linker.ld)) | `0x8008_0000` ([`linker_hanoip.ld`](file:///Users/dhan/IndOS/kernel/linker_hanoip.ld)) |
| **Boot Header** | Raw flat binary (`indk.bin`) | 64-byte Linux header with `ARM\x64` magic at offset `0x38` |
| **Boot Image Container** | Direct `-kernel` load | Android Boot Header v2 with embedded DTB and Ramdisk |
| **Exception Level** | EL1 entry directly from QEMU | ABL handover in EL2/EL1; `boot.s` handles EL2 drop |
| **Serial Console** | ARM PL011 UART MMIO `0x0900_0000` | Disabled (`console_base = 0`); Qualcomm GENI UART `0x0a88_0000` |
| **Display Pipeline** | None / Headless serial | Continuous Splash Framebuffer at `0x9c00_0000` (1080x2460 32-bit ARGB) |
| **Device Tree Source** | QEMU dynamic FDT (`0x4800_0000`) | Embedded Qualcomm `hanoip.dtb` (343,054 bytes, magic `0xd00dfeed`) |

---

## 5. Physical Validation Build Provenance & Artifacts

The Hanoip kernel image and Android boot package were built via `make kernel-hanoip`:

- **Target Architecture:** `aarch64-unknown-none`
- **Compiler:** `rustc 1.82.0` / Cargo
- **Linker Base:** Physical DRAM `0x8008_0000`
- **Embedded Components:**
  - Microkernel Binary: 292,072 bytes (`indk-hanoip.bin`)
  - Initial Ramdisk: 16,978,469 bytes (`stock_ramdisk.img`)
  - Device Tree Blob: 343,054 bytes (`hanoip.dtb`, magic `0xd00dfeed`)

### Cryptographic Checksums of Built Artifacts

| Artifact | File Path | File Size | SHA-256 Checksum |
|---|---|---|---|
| **Kernel ELF** | `kernel/target_hanoip/aarch64-unknown-none/debug/indk` | 10.9 MB | `7dbb2fbec733bade6b92df65fc6ebb6e9f174dbd653f1946cb24d7d7b91c820b` |
| **Raw Binary** | `target/indk-hanoip.bin` | 285 KB | `2fc394ed13864a4a48a88dbe0813703c31581475d1e514dce5b6ffe98c0538e1` |
| **Android Boot v2** | `target/indos-hanoip-boot.img` | 17.6 MB | `65d2759136683eefa749d3b284013fb37c1747f8e77d4690b6f99358d90df926` |
| **Android Boot v3** | `target/indos-hanoip-boot-v3.img` | 17.3 MB | `3a9b12ab8d28f2ef96887677498111644d20a305dfffdb07a64eecdb758a124c` |
| **MMU Diag Raw** | `target/indk-hanoip-mmudiag.bin` | 206 KB | `ab9f2e8f98e37e85d697f944071f7da856a69f98f7cb7fd8b6a4efdf04852b02` |
| **MMU Diag Boot v2** | `target/indos-hanoip-mmudiag.img` | 17.5 MB | `fcd1454b1adfadd6d9ee9c90780a555253460c6e6e10a3dba087090a7db4d453` |

---

## 6. Physical Validation Checklist Summary

| Criterion | Expected Observable Evidence | Physical Source | Status |
|---|---|---|:---:|
| **1. Bootloader Handover** | Fastboot reports `Booting ... OKAY` | Fastboot USB CLI | **PASSED** |
| **2. Initial CPU / EL State** | Execution drops cleanly from EL2 to EL1h | `boot.s` `CurrentEL` check | **PASSED** |
| **3. Early Stack Setup** | SP initialized to `__stack_top` (`0x8010_0000`), 16B aligned | `linker_hanoip.ld` | **PASSED** |
| **4. Exception Vectors** | `VBAR_EL1` armed with 2048-byte aligned vector table | `boot.s` vector load | **PASSED** |
| **5. UART Serial Output** | MSM GENI Serial output @ 115200 baud | Physical Debug Cable (EDL/UART) | **NOT CONNECTED** |
| **6. Continuous Splash Display** | Indigo boot splash & telemetry card rendered on Tianma panel | Physical Screen (`0x9c00_0000`) | **PASSED (Founder Confirmed)** |
| **6B. Dual-Granule MMU Diagnostic** | Hardware MMU diagnostic HUD rendered with `DIAGNOSIS STATUS: PASSED` | Physical Screen (`0x9c00_0000`) | **PASSED (Founder Confirmed)** |
| **7. Kernel Execution** | Microkernel main loop running without halt or reboot | Physical Device | **PASSED (Founder Confirmed)** |
| **8. Memory Isolation / Partition** | Zero flash writes; stock slot B preserved | ABL Partition Table | **PASSED** |
| **9. Touch Screen Input & UX (`SP-78/79`, `UX-01..05`)** | `ILI7807S` touch hit-testing, navigation, gestures & `UX-01..UX-05` flows | Physical Moto G60 Touchscreen (`29e34ad` + `2026-11-28`) | **HARDWARE VERIFIED & FOUNDER ACCEPTED** |
| **10. Storage Driver** | UFS controller and block mount | UFSHCI RO probe (`ufs_hanoip.rs`) + `INV-UFS-JRN-003` write lock | **PARTIAL (Read-Only Probe; RW Blocked per Rule N-06)** |

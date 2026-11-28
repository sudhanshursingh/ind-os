# IndOS SP-70B Hardware Acceptance Report

**Milestone:** SP-70B-HW — Physical Hardware Discovery & DTB Validation  
**Target Hardware:** Motorola Moto G60 4G (`hanoip`), Qualcomm Snapdragon 732G (`SM7150`)  
**Repository:** `/Users/dhan/IndOS`  
**Report Date:** 2026-11-27  
**Verdict:** **PASS** *(Physical RAM-only boot and hardware inventory discovery confirmed via user-supplied physical dashboard transcription; individual runtime hex address confirmation subject to OCR transcription limitations noted below.)*

---

## 1. Build Artifact Identification

Verified directly on the host workstation prior to physical boot:

| Artifact / Target | Size | SHA-256 / Metadata |
|---|---|---|
| Boot Image (`V2`, booted on device) | `724,992` bytes (`0.69 MB`, `708 KB` fastboot transfer) | `223d1d2665441f109a675ab7df7a2876346c44198374236efa0df05a437fa941` |
| Kernel Flat Binary (`target/indk-hanoip.bin`) | `376,832` bytes | `47861baa9a362769d95e0159e52202af2933bde6963be9cedbe5e574606dc4f5` |
| Kernel ELF (`kernel/target_hanoip/aarch64-unknown-none/debug/indk`) | `7,668,200` bytes | Built via `make kernel-hanoip` (`rustc 1.82.0`, `dev` profile) |
| Bundled Offline DTB (`tools/hanoip_assets/hanoip.dtb`) | `343,054` bytes | Embedded by `tools/package_boot_image.py` at load `0x81F0_0000` |
| V3 Image (`target/indos-hanoip-boot-v3.img`) | `380,928` bytes | Packaged alongside V2; not used for `fastboot boot` |

Kernel source files modified for SP-70A/SP-70B relative to `HEAD` (with [page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs) untouched and all unrelated workspace modifications preserved):
- [kernel/src/mm/dtb.rs](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs)
- [kernel/src/mm/frame.rs](file:///Users/dhan/IndOS/kernel/src/mm/frame.rs)
- [kernel/src/mm/mod.rs](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs)
- [kernel/src/main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs)
- [kernel/src/verification.rs](file:///Users/dhan/IndOS/kernel/src/verification.rs)
- [kernel/src/hal/platform/hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs)
- [kernel/src/hal/platform/touch_controller_core.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/touch_controller_core.rs) *(SP-70A)*
- [kernel/src/panic.rs](file:///Users/dhan/IndOS/kernel/src/panic.rs) *(SP-70A)*

---

## 2. Device Detection & Physical Boot Result

### Host Fastboot Output (Directly Observed)
- `fastboot devices`: `ZD2225QGHM	 fastboot`
- `fastboot getvar product`: `product: hanoip`
- `fastboot getvar is-userspace`: `is-userspace: no`
- Command executed (RAM-only, zero partition writes):
  ```bash
  fastboot boot target/indos-hanoip-boot.img
  ```
- Transfer & boot result:
  ```text
  Sending 'boot.img' (708 KB)                        OKAY [  0.018s]
  Booting                                            OKAY [ 10.389s]
  Finished. Total time: 10.407s
  ```
- Post-boot host USB / serial check (>40 seconds after boot):
  - `fastboot devices`: empty (device exited bootloader into IndOS).
  - `adb devices`: empty (device did not reset back into stock Android).
  - `/dev/tty.usb*`: none present (no USB-UART debug bridge attached).

### Physical Device Screen Result (User-Supplied Dashboard Transcription)
- Device transitioned cleanly from the pre-MMU splash to the post-MMU higher-half runtime dashboard (`FB OK`).
- Physical hardware stayed powered on and stable without an APCS watchdog reset or exception trap.

---

## 3. Runtime DTB Information vs. Bundled Offline Asset

*Distinction:* Offline asset metrics come directly from [tools/hanoip_assets/hanoip.dtb](file:///Users/dhan/IndOS/tools/hanoip_assets/hanoip.dtb) via host parsing; runtime metrics come from the user-supplied physical Moto G60 SP-70B dashboard transcription.

| Field | Offline Bundled Asset (`hanoip.dtb`) | Physical Runtime Dashboard (User Transcription) |
|---|---|---|
| DTB Validation Status | `Valid` (FDT v17/16) | `VALID` |
| DTB Address | Packaged target `0x81F0_0000` ([package_boot_image.py](file:///Users/dhan/IndOS/tools/package_boot_image.py#L48-L49)) | Approx. `0x854FE800` *(OCR-approximate; exact hex unconfirmed)* |
| DTB Total Size | `343,054` bytes | `536,353` bytes *(larger bootloader-supplied/merged FDT)* |
| `/memory` Node Status | `PlaceholderZero` (`0x0 + 0x0`) | Populated by bootloader (`MEM SOURCE: DTB`) |
| Memory Discovery Source | `FallbackPlaceholderMemoryNode` | `DTB` |
| `/memreserve/` Entries | `0` | `8` |

**Engineering observation:** Because the runtime DTB size (`536,353` bytes) exceeds the bundled `hanoip.dtb` (`343,054` bytes), Qualcomm ABL delivered a bootloader-modified/merged DTB (supplying live `/memory` banks, `/memreserve/` records, and additional device nodes) via `x0` into [boot.s](file:///Users/dhan/IndOS/kernel/src/arch/aarch64/boot.s#L30-L114).

---

## 4. RAM Discovery & Allocator Safety Analysis

- **Runtime RAM Discovery (User Transcription):**
  - **RAM Banks:** `12`
  - **Total Discovered RAM:** `6,692 MB`
- **Allocator Window Enforcement ([mm/mod.rs](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs#L106-L135)):**
  - `select_safe_allocator_window()` selected the bank covering kernel load (`0x8008_0000`) and clamped `FRAME_ALLOCATOR` strictly to the proven SP-70A `256 MB` ceiling (`allocator_window_size <= 256 MB`), confirming zero allocator expansion beyond SP-70A bounds.
  - Because runtime individual bank base/size hex values suffered OCR corruption in transcription, exact runtime bank boundaries are not reproduced verbatim here.

---

## 5. Kernel & Firmware Reserved-Memory Verification

- **IndOS Static Reservations (ELF & Linker Ground Truth from [indk](file:///Users/dhan/IndOS/kernel/target_hanoip/aarch64-unknown-none/debug/indk)):**
  - Pre-kernel DRAM (`< 0x8008_0000` if bank starts at `0x8000_0000`): `0x8000_0000 .. 0x8008_0000` (`512 KB`)
  - Kernel image + `512 KB` early stack (`__text_start` .. `__kernel_image_end`): `0x8008_0000 .. 0x8016_0000` (`896 KB`)
  - Early kernel heap (`DEFAULT_HEAP_SIZE`): `1,024 KB` allocated contiguously after `__kernel_image_end`
  - Runtime DTB region: reserved via `allocator.mark_reserved(dtb_ptr, report.dtb_size)` in [mm/mod.rs](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs#L194-L196)
- **DTB Reserved-Memory Discovery (User Transcription vs. Offline Asset):**
  - Physical runtime dashboard reported **`22` static** reservations, **`6` dynamic** allocations, and **`8` `memreserve` entries** (compared with `18` static, `6` dynamic, and `0` `memreserve` in bundled [hanoip.dtb](file:///Users/dhan/IndOS/tools/hanoip_assets/hanoip.dtb)).
  - In [mm/frame.rs](file:///Users/dhan/IndOS/kernel/src/mm/frame.rs#L85-L114), `PageFrameAllocator::mark_reserved()` intersects every static DTB reserved range and `/memreserve/` range against `[allocator_window_base, allocator_window_base + allocator_window_size)`. In bundled [hanoip.dtb](file:///Users/dhan/IndOS/tools/hanoip_assets/hanoip.dtb), critical firmware `no-map` regions (`hyp_region@85700000`, `xbl_aop_mem@85e00000`, `sec_apps_region@85fff000`, `smem@86000000`, `removed_region@86200000`, `camera_region@8ab00000`, `modem_region@8b000000`) intersect `[0x8000_0000 .. 0x9000_0000)` starting at `0x8570_0000`, and are automatically excluded from allocation.
- **Note on Runtime DTB Address Near `hyp_region`:** The OCR-approximate runtime DTB address (`~0x854FE800`, size `536,353` bytes ≈ `0x82F21`) falls inside `0x854F_E800 .. ~0x8558_1721`, below the bundled `0x8570_0000` `hyp_region` boundary, and is protected via `mark_reserved`. Exact runtime `SAFE CEIL` and DTB base hex require direct uncorrupted visual confirmation.

---

## 6. MMIO Inventory Comparison

Read-only DT inspection policy held throughout SP-70B (zero MMIO reads/writes, zero clock writes, zero IRQ unmasking):

| Subsystem | Offline Bundled Asset (`hanoip.dtb`) | Physical Runtime Dashboard Status | Current TTBR1 Map ([page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs#L448-L478)) |
|---|---|---|---|
| GICv3 Interrupt Controller | `arm,gic-v3` GICD `0x17A0_0000+0x1_0000`, GICR `0x17A6_0000+0x10_0000` `[ok]` | Discovered (`Not mapped`) | Not mapped |
| PDC | `qcom,pdc-sdmmagpie` `0x0B22_0000+0x400` `[ok]` | Discovered (`Not mapped`) | Not mapped |
| ARM Generic Timer | `arm,armv8-timer` (`19,200,000 Hz`) + mem `0x17C2_0000+0x1000` `[ok]` | `TIMER: 19200000HZ` *(frequency read only; IRQ not active)* | Sysreg only; `0x17C2_0000` not mapped |
| TLMM / Pinctrl | `qcom,sdmmagpie-pinctrl` `0x0340_0000+0xDC_2000` (`touch pinctrl` `pmx_ts` found) | `Touch pinctrl: FOUND` | Partial (`0x0340_0000..0x03A0_0000`, `6 MB`) |
| Display (SDE / DSI) | `qcom,sde-kms` `0x0AE0_0000+0x84208`, DSI `0x0AE9_4000`/`0x0AE9_6000` | Discovered (`Not mapped`) | Not mapped (`SimpleFB` mapped at `0x9C00_0000`) |
| QUP / UART / I2C | `0x0088_C000` HS UART `[ok]`, `0x00A8_8000` console `[dis]`, `0x00A8_C000` I2C `[ok]` | Discovered (`38` total MMIO nodes) | Partial (`0x00A8_0000..0x00B0_0000` only) |
| Storage (UFS / SDHCI) | `ufshc@1d84000`, `sdhci@7c4000`, `sdhci@8804000` (`[dis]` in base DTB) | Discovered (`Not mapped`) | Not mapped |

---

## 7. Host Test & Compilation Results

- **DTB parser host unit suite** (`rustc --test --edition 2021 kernel/src/mm/dtb.rs`): **11 passed, 0 failed** (valid multi-bank + MMIO + reserved parsing, real `hanoip.dtb` asset test, invalid magic, truncated header, invalid total size, malformed structure/offsets, invalid memory range, reserved-memory overlap checks, overlapping RAM banks, arithmetic overflow, and empty/placeholder memory inventory).
- **Frame reservation host test** (`rustc --test --edition 2021 kernel/src/mm/frame.rs`): **1 passed, 0 failed** (`test_mark_reserved_clips_disjoint_and_overlapping_ranges`).
- **Workspace check** (`make check`): Passed (`aarch64-indk`, `devmgr`, `testsuite`).
- **Hanoip boot build** (`make kernel-hanoip`): Passed (`724,992`-byte V2 image packaged cleanly).

---

## 8. Known Limitations

1. **OCR Transcription Corruption on Hex Addresses:** Several hexadecimal addresses from the phone dashboard photograph (including exact runtime `DTB ADDR`, `BANK 0`, individual reserved ranges, `SAFE CEIL`, and runtime `GIC`/`GICR` hex addresses) were corrupted by OCR in the supplied transcription; exact runtime hex values are therefore not treated as verified for page-table coding.
2. **Secondary MMIO Register Range Visibility:** The SP-70B dashboard row renderer (`draw_mmio_row`) displays `base + size` for the primary `reg` tuple only and omits `aux_base + aux_size` (`GICR` in `arm,gic-v3`), so the runtime `GICR` range was not visually printed on screen.
3. **No Serial UART Capture:** Moto G60 has no PL011 UART, and GENI UART is uninitialized/disabled, preventing automated host capture of `log_info!` boot tables.
4. **No Subsystem Functional Proof Beyond Read-Only Discovery:** `TIMER: 19200000HZ` and MMIO node discovery confirm read-only register/DT presence only—not GIC interrupt delivery, timer PPI firing, touch controller operation, or storage/UFS functionality.

---

## 9. Final Verdict

**PASS (SP-70B-HW Physical Boot & Hardware Discovery Accepted)**

- Physical RAM-only boot succeeded cleanly without flashing partitions.
- Higher-half execution (`FB OK`) and SP-70A stability were preserved.
- Runtime bootloader-supplied DTB (`VALID`, `536,353` bytes) was parsed safely, discovering `12` RAM banks (`6,692 MB`), `22` static + `6` dynamic + `8` `memreserve` reservations, and `38` MMIO nodes without probing hardware registers or expanding the `256 MB` allocator window.
- Proceeding to **SP-71A (Read-Only GICv3 Architecture Audit)** is authorized; **do not hardcode OCR-transcribed hex addresses into `page_table.rs` until exact runtime `GICD`/`GICR` verification is completed.**

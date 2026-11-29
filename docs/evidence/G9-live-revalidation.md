# Gate G9 Revalidation & Hardware Audit Report (`SP-70..SP-109`)

**Document ID:** `INDOS-G9-REVALIDATION-2026-11-29`  
**Phase:** Phase 9 — Moto G60 (`hanoip`) Bring-Up & HAL Audit (`SP-70..SP-109`)  
**Policy Note:** Pre-purge Oct-27 G9 ratification claims ([gate-g9-audit-report.md](file:///Users/dhan/IndOS/docs/evidence/gate-g9-audit-report.md)) and `efe308b`-purged fake stubs remain superseded (`DEBT-10`). Gate G9 remains **`IN PROGRESS / PARTIAL`**, separating verified physical milestones from `SP-80..109` software protocol contracts and unimplemented silicon drivers (`MATRIX-HW-001`).

---

## 1. Verified Hardware Milestones (`SP-70..SP-79`) — Preserved Clean

1. **Physical Boot, Core, GICv3, Timer & MMU (`SP-70..73`, `FOUNDER ACCEPTED`):**
   - Non-destructive RAM boot (`fastboot boot target/indos-hanoip-boot.img` & `target/indos-hanoip-mmudiag.img`) on `ZD2225QGHM` (`hanoip` XT2135-2 / SM7150): Core 0 Kryo 470 EL1h, APCS WDT disarm/pet, `6,692 MB` DTB discovery safely clamped to `256 MiB`, GICv3 NS Group 1 + `PPI=18` (`100.0 Hz`), and Dual-Granule `16KB/4KB` MMU (`DIAGNOSIS STATUS: PASSED`).
   - Fresh cross-target build & boot-image verification (`make kernel-hanoip`, `make kernel-hanoip-mmudiag`) validates DTB (`343,054 B`, `0xd00dfeed`) and disjoint ARM64 DRAM geometry cleanly.
2. **Physical Display, Ind Surface v2 & Touchscreen (`SP-76..79`, `FOUNDER ACCEPTED`):**
   - Frozen `29e34ad` touchscreen baseline (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, `tools/convert_fw.rs`) preserved bit-for-bit (`git diff 29e34ad` empty) per `Rule N-06`.
   - `simplefb` `1080x2460` double-buffered scanout and `UX-01..UX-05` host/physical functional baseline verified (`tools/emulator_ui_test.rs`).
3. **UFS 2.1 Storage & Write-Guard (`SP-74..75`, `PARTIAL / RO GUARD`):**
   - Read-only clock-gated UFSHCI probe (`ufs_hanoip.rs`) and `.bss` IndFS WAL crash recovery pass host unit tests; physical NAND writes remain blocked by `INV-UFS-JRN-003` (`Rule N-06`).
4. **Read-Only Bootloader Presence Probe (`fastboot` `ZD2225QGHM`):**
   - Non-destructive `fastboot -s ZD2225QGHM getvar` inspection confirms attached EVT/PVT unit (`product: hanoip`, `sku: XT2135-2`, `current-slot: b`, `slot-successful:_b: yes`, `securestate: flashing_unlocked`, `battery-voltage: 4242` mV) with zero flash writes and stock Slot B preserved.

---

## 2. `SP-80..109` Software Protocol & Honesty Contracts (`hanoip_subsystems.rs`)

Implemented pure hardware-independent contracts in [hanoip_subsystems.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_subsystems.rs) with **zero `unsafe` code**, **zero fake MMIO probes**, and **zero mocked driver states**, verified via `rustc --edition 2021 --test`:

- **`MATRIX-HW-001` Ground-Truth Registry (`SP-104`):** Encodes all 16 subsystems with DT-reconciled physical base addresses from `tools/hanoip_assets/hanoip.dts` (`qcom,spmi@c440000` `0x0C44_0000`, `tsens@c222000` `0x0C22_2000`, `ssusb@a600000` `0x0A60_0000`, `qcom,icnss@18800000` `0x1880_0000`, `qcom,lpass@62400000` `0x6240_0000`), strictly reporting `UnavailableNoDriver` (`"UNAVAILABLE"`) for `SP-80..95` peripherals, `ReadOnlyGuarded` for UFS, and `OutOfScopeRuleN01` for Hexagon DSP.
- **`SP-80` / `SP-81` SPMI & Battery Bounds:** 20-bit SPMI address encoder/decoder (`sid < 16`) and Li-Ion safe-operating evaluator (`2800..=4450 mV`, `0..=450 deci-C`).
- **`SP-82` TSENS & Thermal Hysteresis Policy:** Strict `VALID_BIT` (`1 << 21`) check + signed 12-bit deci-Celsius decode and conservative governor (`40.0 C` throttle enter, `38.0 C` hysteresis exit, `45.0 C` critical cutoff).
- **`SP-84` / `SP-86` DWC3 Event Ring & Non-TCB Firmware Policy:** 4 KiB-aligned power-of-2 GEVNT cursor bounds and Bible §14.3 / `Rule N-01` firmware gate (`executes_in_tcb == false`, `sandbox_isolated == true`, non-zero SHA-256, `<= 2 MiB`).
- **`SP-89..95` PCM & Sensor Contracts:** Audio PCM period/frame geometry bounds and strict monotonic nanosecond sensor timestamp guard.

---

## 3. Explicit Physical Hardware & Gate G9 Non-Claims (`UNAVAILABLE` / Open)

Gate G9 is **NOT closed/ratified** because the following remain unimplemented or unmeasured on physical silicon:

- **`SP-80..85` (PMIC `PM6150/PM6150L` SPMI, Fuel Gauge, `TSENS`, USB `DWC3`):** Physical MMIO/SPMI drivers are **`UNAVAILABLE`** (hardware interrupts, charger/fuel-gauge ADC, and live TSENS silicon reads unimplemented).
- **`SP-86..95` (Wi-Fi/BT `WCN3990`, Audio `LPASS`/Codec, IMU/ALS/Mag Sensors, HW Concurrency):** Physical drivers are **`UNAVAILABLE`**.
- **`SP-74..75` Persistent Storage:** Physical UFS NAND writes remain disabled (`INV-UFS-JRN-003` / `Rule N-06`).
- **`SP-96..109` & `G9.5` Performance:** On-device NEON AIS runtime, G5 multi-daemon EL0 runtime on `hanoip`, 10x physical cold-boot reproducibility, `DEBT-03` post-remediation physical UI re-exercise, and `G9.5` hardware FPS/latency benchmarks remain open.

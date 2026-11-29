# Ind OS Hardware Compatibility Matrix (`hanoip` — Physical Ground Truth)

**Document ID:** MATRIX-HW-001  
**Target Device:** Motorola Moto G60 4G (`hanoip`, XT2135-2 / Qualcomm SM7150-AC Snapdragon 732G)  
**Standard:** PRD-001 §8.3, Development Bible §8.15, Rules N-02, N-06, N-13  
**Reconciled Date:** 2026-11-28 (Supersedes pre-purge Oct-27 placeholder claims)

---

| # | Subsystem / Component | Physical Silicon / Hardware | Current IndOS Status | Empirical Evidence / Notes |
| :-: | :--- | :--- | :---: | :--- |
| 1 | **Boot-Chain & Recovery** | Qualcomm PBL / ABL Fastboot + EDL `9008` | **WORKS (RAM Boot)** | Non-destructive `fastboot boot target/indos-hanoip-boot.img` verified on `ZD2225QGHM` (`SP-72`, `29e34ad`). Flash/AVB2 custom partition install unexecuted (`Rule N-06`). |
| 2 | **CPU Core & MMU** | Kryo 470 ARM64 + Dual-Granule MMU (`16KB` TTBR1 / `4KB` TTBR0) | **WORKS (Core 0)** | `SCTLR_EL1.M=1`, `DIAGNOSIS STATUS: PASSED` on physical phone (`MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md`). Secondary cores (SMP) not enabled on `hanoip`. |
| 3 | **Interrupts & Timer** | ARM GICv3 (`GIC-600`, NS Group 1) + Generic Timer (`PPI=18`) | **WORKS** | Live `100.0 Hz` ticks (`SPUR=0`, `UNEX=0`, `>152,700` interrupts) verified in `SP-71CD` (`SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md`). |
| 4 | **System Memory (DRAM)** | 6 GB LPDDR4X (`6,692 MB` via runtime DTB) | **WORKS (Bounded)** | Runtime DTB memory & reserved holes parsed; kernel allocator safely clamped to `256 MiB` (`0x8000_0000..0x9000_0000`, `SP-70B`). |
| 5 | **Watchdog Protection** | Qualcomm APCS Watchdog (`0x17C1_0000`) | **WORKS** | Disarmed & petted safely without spurious resets (`qcom_watchdog.rs`). |
| 6 | **Display Panel** | Tianma `tm_ili7807s_fhd_vid` (`1080x2460`) via ABL `simplefb` + MDSS RO probe | **WORKS (CPU SW)** | Active `0x9C00_0000` / `0x9D00_0000` double-buffered `Normal_NC` scanout (`PEN-004` CPU rendering; no Adreno GPU or hardware VSYNC overlay). |
| 7 | **Touchscreen Digitizer** | Ilitek `ILI7807S` TDDI over QUPv3 SE6 SPI + GPIO9 (`0x7F` dual-edge) | **WORKS (Frozen Baseline)** | `90,624B` 3-block IRAM load, Tag `0xB0` relocation (`0x020870`/`0x020670`), DMA1 CRC pass, physical touch confirmed (`29e34ad`). GPIO9 uses working dual-edge rather than falling-edge. |
| 8 | **Physical Side Buttons** | `K58` Assistant Key + Volume Up/Down GPIO inputs | **WORKS** | Debounced K58 short/long switch parity wired (`touch_controller_core.rs` + `kernel/src/ui/a11y.rs`). |
| 9 | **Serial Console (UART)** | QUPv3 SE3 (`0x0088_C000`) / SE8 (`0x00A8_8000`) | **PARTIAL / DISABLED** | Probe validates GCC Wrap0 clocks; physical TX serial console disabled (`console_base = 0`); output via display HUD (`SP-73`). |
| 10 | **Mass Storage (UFS 2.1)** | SKhynix 128 GB UFSHCI (`0x01D8_4000`) | **PARTIAL (Read-Only Guard)** | Clock-gated UFSHCI register probe + in-RAM IndFS WAL crash recovery (`SP-74/75`). Physical NAND writes **strictly blocked** by `INV-UFS-JRN-003` (`UNAVAILABLE` for persistence). |
| 11 | **Power Management (PMIC)** | Qualcomm PM7150 / PM7150L (`qcom,pm6150` / `qcom,pm6150l` on `qcom,spmi@c440000`) | **UNAVAILABLE** | No physical SPMI or battery ADC driver (`SP-80/81` mocks purged in `efe308b`). Protocol/bounds layer only in `hanoip_subsystems.rs`. |
| 12 | **Thermal Management** | Qualcomm TSENS (`tsens@c222000` / `c223000`, `qcom,tsens24xx`) | **UNAVAILABLE** | No physical TSENS driver (`SP-82` mock purged in `efe308b`; earlier drafts cited `0x01F0_8000`). Hysteresis policy in `hanoip_subsystems.rs`. |
| 13 | **USB Interface** | Synopsys DWC3 USB (`ssusb@a600000` / `dwc3@a600000`) | **UNAVAILABLE** | No DWC3 USB runtime driver (`SP-84/85` unimplemented). Event-ring cursor bounds only in `hanoip_subsystems.rs`. |
| 14 | **Wi-Fi / Bluetooth** | Qualcomm WCN3990 (`qcom,icnss@18800000`, `qca,wcn3990`) | **UNAVAILABLE** | No radio, IPC-QMI, or firmware loader on `hanoip` (`SP-86..88` unimplemented). §14.3 non-TCB digest gate only in `hanoip_subsystems.rs`. |
| 15 | **Audio / Sensors / Camera / Biometrics** | WCD9385 / LPASS (`0x6240_0000`) / IMU / Spectra 350L / FPC1020 | **UNAVAILABLE** | Zero physical drivers implemented (`SP-89..95` unimplemented). PCM geometry & timestamp guard only in `hanoip_subsystems.rs`. |
| 16 | **Neural Accelerator (DSP)** | Qualcomm Hexagon 688 DSP | **OUT-OF-SCOPE (`Rule N-01`)** | Closed-source proprietary blob excluded from TCB per Rule N-01. |

# Ind OS Hardware Reference Map (`hanoip` SM7150 & QEMU `virt`)

- **Purpose:** Authoritative Level 2 hardware reference separating hardware discovery, driver implementation, initialization, functional validation, physical Moto G60 validation, and known limitations.
- **Scope:** Primary physical target **Motorola Moto G60 4G (`hanoip`, Qualcomm SM7150)** and development emulator **QEMU `virt` ARM64**. Preserves all frozen hardware acceptance evidence (`29e34ad` Touch, `SP-74/75` Slot A persistent UFS boot, `SP-70B..73`, `SP-76/77`).
- **Last Updated:** `2026-12-06` (reconciled through git `HEAD` `72d24a6` + Dec 5–6 working tree)
- **Status:** `ACTIVE — CANONICAL HARDWARE TRUTH MATRIX`
- **Relevant References:**
  - [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](file:///Users/dhan/IndOS/INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md) (**FROZEN** `29e34ad` Touch Acceptance)
  - [MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md](file:///Users/dhan/IndOS/docs/evidence/MOTO-G60-PHYSICAL-HARDWARE-VALIDATION.md)
  - [SM7150_UFS_HARDWARE_SPEC.md](file:///Users/dhan/IndOS/docs/architecture/SM7150_UFS_HARDWARE_SPEC.md)
  - [MOTO_G60_BACKLIGHT_SPEC.md](file:///Users/dhan/IndOS/docs/architecture/MOTO_G60_BACKLIGHT_SPEC.md)
  - [FRAMEBUFFER_COMPATIBILITY_REPORT.md](file:///Users/dhan/IndOS/docs/engineering/FRAMEBUFFER_COMPATIBILITY_REPORT.md)
  - [SP-74-75-STORAGE-RESILIENCE-REPORT.md](file:///Users/dhan/IndOS/docs/engineering/SP-74-75-STORAGE-RESILIENCE-REPORT.md)

> [!CAUTION]
> **Critical Rule (`Rule N-02` / `N-13`):**
> 1. Never confuse hardware discovery (`DTB` / `PIDR2` read) or host unit-tested driver code with working physical hardware.
> 2. Never mark a well-engineered driver as broken merely because physical Moto G60 validation has not yet run; record its exact validation stage honestly across Columns 1–6 below.
> 3. **Preserved Acceptance:** Touch on `ILI7807S` (`29e34ad`) and Slot A Persistent UFS Boot (`c98fa6d`) are physically validated on `ZD2225QGHM` — do not reopen without new reproducible failure evidence.
> 4. **Architecture Note:** `WCN3990` wireless uses Qualcomm **ICNSS/SNOC + RPMh + SMEM/GLINK/QRTR/QMI/PIL**, NOT PCIe (`ath10k_pci`).

---

## 1. SoC & Target Device Profile

| Parameter | Primary Hardware (`hanoip`) | Development Emulator (`qemu-virt`) |
|---|---|---|
| **Device / SoC** | Motorola Moto G60 4G (`hanoip`, unit `ZD2225QGHM`) / Qualcomm **SM7150** (Snapdragon 732G) | QEMU `virt` (`-machine virt`, headless PL011) |
| **CPU Cluster** | Kryo 470 Octa-Core ARM64 (6× Cortex-A55 + 2× Cortex-A76; Cortex errata checked) | Cortex-A53/A57/A72 (`-smp 4` in QEMU tests) |
| **Granule / MMU** | Dual-Granule (`16 KiB` `TTBR1_EL1` kernel + `4 KiB` `TTBR0_EL1` user); EL2->EL1 drop in `boot.s` | Dual-Granule (`16 KiB` `TTBR1_EL1` + `4 KiB` `TTBR0_EL1`) |
| **RAM** | `6 GiB` LPDDR4X (`256 MiB` safe kernel bootstrap window `0x8000_0000..0x9000_0000` excluding `no-map`) | Configurable (`512 MiB` default in QEMU tests) |
| **Storage** | UFS `2.1` (`0x01D8_4000`) + optional microSD (`SDHCI2` `0x0880_4000`) | VirtIO-MMIO Block (`4 KiB` sectors) |
| **Display & Touch** | Tianma 6.78" `ILI7807S` TDDI LCD `1080×2460` (`simplefb` `0x9C00_0000`/`0x9D00_0000`), SE6 SPI Touch | No GPU/FB scanout (`SYS_FB_INFO.phys_base = 0`); PL011 UART console |
| **Connectivity** | Qualcomm `WCN3990` (SNOC Wi-Fi `0x1880_0000`, SE3 HSUART BT `0x0088_C000`) + SM7150 Modem | VirtIO-Net reference stub / simulated loopback |
| **PMIC / Power** | `PM6150` (SID `0`/`1`) + `PM6150L` (SID `4`) over SPMI Arbiter v5 + RPMh (`apps_rsc`/`cmd_db`) | PSCI shutdown / PL031 RTC |
| **Recovery Paths** | Unlocked Bootloader Fastboot + Qualcomm EDL `9008` (`Rule N-06`) | Fresh container / disk image reset |

---

## 2. Physical Memory Map, Carveouts & MMIO Apertures (`SM7150`)

Verified in [mm/layout.rs](file:///Users/dhan/IndOS/kernel/src/mm/layout.rs), [mm/dtb.rs](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs), [hanoip_resources.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_resources.rs), and subsystem drivers:

| Physical Address / Range | Size / Notes | Purpose & Security / Cache Policy |
|---|---|---|
| `0x0010_0000` | `0x000A_0000` | `HANOIP_GCC_FULL_BASE` — SM7150 Global Clock Controller (UFS/GENI/SDHCI/Camera/USB CBCRs & RCGRs) |
| `0x0078_0000` / `0x0078_0200` | `0x4000` | `HANOIP_TCSR_HSUSB_BASE` / `TCSR_QUSB_EFUSE_PHYS` |
| `0x0088_0000` (`QUP0`) | `0x0002_0000` | Wrap0 GENI engines: `0x0088_8000` I2C0 (`AW882xx@0x34`), **`0x0088_C000` SE3 BT HSUART**, **`0x0089_0000` SE6 SPI (`ILI7807S`)** |
| `0x00A8_4000` / `0x00A8_8000` / `0x00A8_C000` | `0x4000` ea | Wrap1 GENI engines: I2C1, `uart@a88000` (serial disabled in production), I2C2 (`FSA4480@0x43`) |
| `0x01D8_4000` / `0x01D8_7000` / `0x01D9_0000` | MMIO | `HANOIP_UFS_MEM_BASE` (UFSHCI 2.1), `UFS_PHY_BASE`, `UFS_ICE_BASE` (`SPI 265`) |
| `0x01F4_0000` | `0x4000` | `HANOIP_TCSR_MUTEX_BASE` — Hardware spinlock mutexes for SMEM/QCOM IPC |
| `0x0350_0000` / `0x0390_0000` / `0x03D0_0000` | TLMM | TLMM GPIO West (`0x0353_A000` GPIO58 K58), North (GPIO 8 RST, 9 INT, 59–61 SPI, 88–89 Vol-Up), South |
| `0x0880_4000` | `0x4000` | `HANOIP_SDHCI2_BASE` — SD/microSD host controller |
| `0x088E_0000` (`0x088E_2000`, `0x088E_7014`) | `0x1_0000` | `QUSB2` PHY & `REFGEN_NORTH_BG` |
| `0x0A60_0000` / `0x0A6F_8800` | MMIO | `HANOIP_DWC3_BASE` (`SPI 133` -> GIC INTID `165`) & `QSCRATCH` |
| `0x0AC4_8000` | `0x4000` | `HANOIP_CAM_CCI_MAP_BASE` — Camera Control Interface |
| `0x0AE0_0000` / `0x0AE9_4000` | MDSS/DSI | MDSS MDP (`0x0AE0_0000`) & `mdss_dsi_ctrl0` (`0x0AE9_4000`) |
| `0x0C22_0000` / `0x0C26_0000` | `0x4000`/`0x8000` | TSENS thermal sensors SROT (`0x0C22_2000`, `0x0C22_3000`) & TM (`0x0C26_3000`, `0x0C26_5000`) |
| `0x0C3F_0000` (`+0x0C`) | `0x4000` | `HANOIP_CMD_DB_PTR_PAGE` / `CMD_DB_PTR_REG` -> shared `no-map` Command DB |
| `0x0C40_A000`, `0x0C44_0000`, `0x0C60_0000`, `0x0E60_0000`, `0x0E70_0000` | SPMI v5 | SPMI PMIC Arbiter v5 CNFG (mapped `0x0C40_8000`), CORE, CHNLS, OBSRVR, INTR |
| `0x17A0_0000` | GICv3 | GICD Distributor + GICR Redistributor bank (`PPI=18` Timer) |
| `0x17C0_0000` / `0x17C1_0000` | APCS | `HANOIP_APCS_IPC_BASE` doorbell / `qcom_watchdog` (`APCS WDT`) |
| `0x1822_0000` | `0x4000` | `HANOIP_APPS_RSC_BASE` (RPMh RSC `apps_rsc`, offset `+0x0D00`) |
| `0x1880_0000` (`0x18A4_0000` CE) | `8 MiB` (`64K` CE) | `HANOIP_ICNSS_MEMBASE` & `WCN3990_CE_MMIO_BASE` (`CE0..CE11`, SNOC) |
| `0x6240_0000` | LPASS | `HANOIP_LPASS_BASE` (Audio DSP — probe / out-of-scope DSP binary `N-01`) |
| `0x8000_0000` (`0x8008_0000` kernel) | `256 MiB` safe cap | Primary DRAM bootstrap window `[0x8000_0000..0x9000_0000)` excluding `no-map` holes |
| `0x85E0_0000` / `0x8600_0000` / `0x8B00_0000` / `0x9750_0000` | `no-map` holes | XBL AOP, SMEM (`2 MiB`), Modem region, WLAN MSA (`0x18_0000`) — excluded from `PageFrameAllocator`; mapped via `NOMAP_SHMEM_VA_BASE` (`0xFFFF_A000_...`) when needed |
| `0x9C00_0000` & `0x9D00_0000` | `32 MiB` | `HANOIP_SPLASH_FB_PRIMARY` / `SECONDARY`, `PTE_ATTR_NORMAL_NC` (`1080×2460` 32bpp `simplefb`) |
| `0xFFFF_8000_0000_0000` | VA Base | `PHYS_DIRECT_MAP` higher-half (`16 KiB` `TTBR1_EL1`) |

---

## 3. Interrupt Assignments & Device Tree Relationships

- **GICv3 (`hanoip`, `drivers/gicv3.rs`):** DTB parser (`mm/dtb.rs`) extracts GICD, multi-region GICR stride, and timer PPI cells. Kernel uses **read-only ID + NS Group 1 activation** without clobbering bootloader Group 0 secure routes. Armed timer interrupt = **`PPI=18` (`INTID 18`)** at `100 Hz`. Lock-free SPI registration table supports `MAX_SPI_HANDLERS = 32`.
- **Selected Hardware SPIs / GPIOs Verified in Code & DTB:**
  - **UFS (`ufs_hanoip.rs`):** `SPI 265` (`0x109`). Currently runs via polled doorbell completion (`UTRLDBR`/`IS`) with explicit timeout & queue quiescing.
  - **USB DWC3 (`usb_dwc3.rs`):** `SPI 133` -> GIC INTID `165`.
  - **Touch (`ilitek_tddi.rs` / `geni_spi.rs`):** TLMM North GPIO 8 (TP Reset), GPIO 9 (TP INT dual-edge `0x7F` active-low, polled reliably at zero lost frames in `29e34ad`).
  - **Side Keys (`touch_controller_core.rs`):** West GPIO 58 (`K58`: short-press `0x58` step, `600 ms` long-press `0x5A` activate), North GPIO 88/89 (Vol-Up), plus PM6150 PON keys (`hanoip_pmic.rs`).
- **Device Tree / DTBO Parsing (`mm/dtb.rs`):** Dynamically discovers memory banks, `/reserved-memory` `no-map` regions (never hardcoded over `no-map` XPU holes), DTBO `vdda-phy-supply` / `vdda-pll-supply` for UFS PHY, GICv3 frames, and GENI bus nodes.

---

## 4. Per-Subsystem Hardware Integration & Validation Matrix

| Subsystem | 1. Configured / Discovered | 2. Driver Implemented | 3. Initialized Successfully | 4. Functionally Validated | 5. Physically Validated (`hanoip` `ZD2225QGHM`) | 6. Known Limitations & References |
|---|---|---|---|---|---|---|
| **Boot Chain & Kryo Core 0 / Dual-MMU** | Yes (`hanoip` DTB + `CurrentEL`) | Yes (`boot.s`, `main.rs`, `arch/aarch64/`, `mm/`) | Yes (EL2->EL1, `TTBR1` 16K + `TTBR0` 4K) | Yes (`mmudiag`, `SP-70B`, `SP-72`, `SP-73`) | **YES** (RAM boot + Slot A UFS boot; `mmudiag`) | Single-core Kryo Core 0 only on `hanoip`; `256 MiB` RAM cap; EL0 userspace on `hanoip` pending (`DEBT-05`). [SP-70B](file:///Users/dhan/IndOS/docs/engineering/SP-70B-HARDWARE-ACCEPTANCE-REPORT.md), [SP-72-73](file:///Users/dhan/IndOS/docs/engineering/SP-72-73-BOOT-AND-CORE-REPORT.md) |
| **GICv3, Timer & APCS WDT** | Yes (DTB GICR/PPI + `0x17C1_0000`) | Yes (`gicv3.rs`, `qcom_watchdog.rs`) | Yes (NS Grp1 + `PPI=18` 100 Hz + early WDT disarm) | Yes (`5` tests + `SP-71CD`) | **YES** (`SP-71CD` / `SP-73` timer + WDT disarm proven) | Non-timer device SPIs largely polled today; multi-core IPIs unexercised on `hanoip`. [SP-71CD](file:///Users/dhan/IndOS/docs/engineering/SP-71CD-GICV3-TIMER-ACCEPTANCE-REPORT.md) |
| **Touchscreen (`ILI7807S` TDDI)** | Yes (SE6 `0x0089_0000`, GPIO 8/9) | Yes (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`) | Yes (`90,624 B` Tag `0xB0` IRAM FW + DMA1 CRC `0xFEA9_BCBD`) | Yes (`8` unit tests + host UI tests) | **YES — FROZEN (`29e34ad`)** Multi-stroke/edge/long-press/UI tap verified | **Protected Frozen Baseline:** Do NOT alter SE6 pins `59–61` or GPIO `8/9`; polled INT9 rather than IRQ-driven. [Touch Acceptance](file:///Users/dhan/IndOS/INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md) |
| **Physical Side Buttons (`K58` / Vol-Up)** | Yes (`0x0353_A000` GPIO58, GPIO88/89) | Yes (`touch_controller_core.rs`) | Yes | Yes (`3` tests) | **YES** (Short `0x58` / `600 ms` `0x5A` nav on Moto G60) | Fallback/accessible navigation alongside capacitive touch (`UX-05` + `29e34ad`). |
| **Display Panel (`simplefb` `1080×2460`)** | Yes (`mdss` `0x0AE0_0000`, `dsi0` `0x0AE9_4000`, FB `0x9C00_0000`) | Yes (`hanoip_display/*`, `display_panel.rs`, `ui/*`: Normal-WB `alloc_cpu_shadow_ram`, clip-culling, backdrop cache, decoupled `TouchIngestRing`, M1..M8/pacing telemetry) | Yes (ABL handoff `simplefb` Video Mode `32 bpp` `NORMAL_NC`, `60/90/120 Hz` / `Auto` cadence) | Yes (`display_panel` `3` tests, `emulator_ui_test` `150`, `CR-UX-002`) | **YES (CPU SW Scanout & UI)** Live Moto G60 photo shows `MDSS 60 Hz`, `0x9C000000`, `SHADOW FB OK`, `VIG0 540x2460`; post-fix RAM boot pending | **Limitations:** (a) No Adreno GPU acceleration (`PEN-004` open); (b) Secondary FB (`0x9D00_0000`) extends slightly past DTB `23 MiB` `cont_splash_region` (`32 MiB` NC aperture); (c) Live DFPS hardware switch stays gated (`dfps_hw_switch=false`) pending physical panel validation. [FB Report](file:///Users/dhan/IndOS/docs/engineering/FRAMEBUFFER_COMPATIBILITY_REPORT.md) |
| **Backlight (`DCS 0x51` / `PM6150L WLED`)** | Partial (`DTBO` WLED vs DCS classification) | Partial (`display_panel.rs` encoders + `settings_store` UI slider) | Read-only DTB/DSI mode probe only | Yes (`display_panel` `2` tests + `emulator_ui_test`) | **PARTIAL / UNVERIFIED ON HW** (UI software dimming works; HW WLED/DCS write unverified) | Physical DTBO disambiguation (`0x51` DCS vs SPMI `0x05D8` WLED) pending physical verification. [Backlight Spec](file:///Users/dhan/IndOS/docs/architecture/MOTO_G60_BACKLIGHT_SPEC.md) |
| **UFS `2.1` Persistent Storage** | Yes (`0x01D8_4000`, DTBO supplies, GPT) | Yes (`ufshci.rs`, `ufs_queue_lifecycle.rs`, `ufs_hanoip.rs`, `persist.rs`) | Yes (Queue quiesce/handoff + `UTRLCNR` gating + IndFS mount) | Yes (`25` kernel tests + `verify_persistent_qemu.py`) | **YES — CLOSED (`c98fa6d` Slot A)** (`indos_persist` / `kpan` / `last_parti*` cross-reboot `2026-11-30`) | Write strictly scoped to safe GPT allowlist (`Rule N-06`); `hanoip_subsystems.rs` table still stale (`ReadOnlyGuarded`). [SP-74-75](file:///Users/dhan/IndOS/docs/engineering/SP-74-75-STORAGE-RESILIENCE-REPORT.md) |
| **SPMI v5 & PMIC (`PM6150`/`PM6150L`)** | Yes (`0x0C44_0000`/`0x0C60_0000`/`0x0E60_0000`) | Yes (`spmi.rs` + `PID_QPNP_RTC_ALARM 0x61` write cap; `hanoip_pmic.rs` + `battery_hanoip.rs` ADC5 `0x44/0x46/0x47` fix) | RO probe + `BAT_THERM` VADC trigger + RTC Alarm `@0x61` sync implemented | Yes (`spmi` `7`, `hanoip_pmic` `2`, `battery_hanoip` `1`, `services::alarm` `1`, `hanoip_probes` `8` unit tests) | **PARTIAL / HW VALIDATION PENDING** (pre-driver RO probe `688a114` only; physical device unattached during `CR-EXEC-001` session) | PM6150 RTC double-read, VADC battery SoC/`BAT_THERM`, SMB5 charger, PON keys, vibrator LDO `0x53` & `@0x61` alarm wake need Moto G60 log verification. |
| **Thermal (`TSENS` `0x0C22_0000`)** | Yes (`tsens0`/`tsens1` SROT & TM) | Yes (`hanoip_probes.rs` + `hanoip_subsystems.rs` governor model) | Live RO poll (`sample_live_tsens_deci_c`) implemented | Yes (`hanoip_probes` unit test) | **PARTIAL / UNVERIFIED** (code implemented, live device reading logs not archived) | Thermal throttling loop vs AIS (`SP-82`/`REQ-PERF-106`) not yet soak-tested on device. |
| **RPMh & QCOM SoC IPC / PIL** | Yes (`apps_rsc 0x1822_0000`, `cmd_db 0x0C3F_000C`, SMEM `0x8600_0000`) | Yes (`rpmh.rs`, `qcom_ipc/*`: SMEM/SMP2P/GLINK/QRTR/SERVREG/QMI/PAS PIL) | Implemented in boot/wireless init (`512 KiB`x`8` PIL streaming + `PAS_SHUTDOWN`) | Yes (`rpmh` `1`, `qcom_ipc` `20` loopback/fault tests) | **NOT VALIDATED ON SILICON** | Modem PIL (`0x8B00_0000`), TZ PAS SMC, and GLINK/QRTR exchange against real SM7150 ADSP/MPSS need physical device logs. |
| **Wi-Fi (`WCN3990` SNOC/ICNSS)** | Yes (`0x1880_0000`, CE `0x18A4_0000`, MSA `0x9750_0000`) | Yes (`wcn3990_wifi.rs`, `wifi_net.rs`, `hanoip_wireless/*`: `32`-entry CE0..4 + SERVREG `0x0023` ACK + `4 KiB` BDF + `HTC_READY` reconnect + `15 s` stall / `35 s` max timeout) | Integrated in async wireless coordinator (`10 ms` active IPC poll + `336 KiB` coherent CE DMA pool) | Yes (`wcn3990_wifi` `5`, `wifi_net` `15`, `qcom_ipc` `20`) | **NOT VALIDATED ON SILICON** | Uses **ICNSS/SNOC** (NOT PCIe); real `WCN3990` QMI WLFW/CE/HTC bring-up and AP scan/WPA2-PSK/DHCP traffic on Moto G60 pending physical test. |
| **Bluetooth (`WCN3990` SE3 HSUART)** | Yes (`0x0088_C000` SE3 UART + shared WCN3990 rails) | Yes (`wcn3990_bt.rs`, `geni_uart.rs`, `hanoip_wireless/*` `12 s` BT deadline, `ui/connectivity.rs`) | Integrated in async wireless coordinator + `vfat_ro`/`ext4_ro` FW load | Yes (`wcn3990_bt` `11`, `geni_uart` `2`) | **NOT VALIDATED ON SILICON** | Needs physical `QCA_WCN3990` EDL TLV/NVM upload, HCI reset & audio/HID pairing confirmation on Moto G60. |
| **USB (`SSUSB` `DWC3` `0x0A60_0000`)** | Yes (DWC3, QUSB2 PHY, QSCRATCH, `SPI 133`) | Yes (`usb_dwc3.rs` CDC-ACM gadget — **uncommitted Dec 5** + `hanoip_probes.rs` RO check) | Probe implemented (`hanoip_probes`), gadget init in `usb_dwc3.rs` | Yes (`usb_dwc3` `2`, `hanoip_probes` `1`) | **NOT VALIDATED ON SILICON** (only pre-driver `688a114` RO probe logged previously) | Host CDC-ACM enumeration (`VID/PID`, descriptors, EP0/bulk TRBs) uncommitted & awaiting physical USB cable test. |
| **Serial UART (`SE3` / `a88000`)** | Yes (`uart@88c000` / `a88000`) | `geni_uart.rs` (for BT SE3) | SE3 repurposed/initialized for WCN3990 BT H4/IBS | Yes (`geni_uart` `2` tests) | **PARTIAL / CONSOLE DISABLED** | Production SM7150 Moto G60 has no exposed external kernel serial console; diagnostics use screen / planned USB CDC-ACM. |
| **GENI I2C & microSD (`SDHCI2`)** | Yes (`I2C0..2`, `SDHCI2 0x0880_4000`) | Yes (`geni_i2c.rs`, `sdhci_hanoip.rs` — **uncommitted Dec 5**) | Integrated in `hanoip_subsystems_hw.rs` / probes | Yes (`geni_i2c` `2`, `sdhci_hanoip` `1`) | **NOT VALIDATED ON SILICON** | Strictly isolated from Touch GPIO `8/9` & SE6 pins; read-only/probe stage only. |
| **Audio (`LPASS`/`AW882xx`/`FSA4480`)** | Yes (`0x6240_0000` LPASS, `I2C0 0x34`, `I2C2 0x43`) | Yes (`audio_hanoip.rs` + APRv2 `AFE_PORT_START`/`ASM_OPEN_WRITE_V3`, `services/audio.rs`, `ui/audio_service.rs` 48kHz PCM ring + WAV/FLAC + focus) | I2C codec ID/jack probe + shared SW PCM ring mixer + APRv2 encoders; ADSP PIL/GLINK runtime pending | Yes (`audio_hanoip` `5`, `audio` `3` decoders, `audio_service` `4`, `services_host_test` `79`) | **NOT VALIDATED ON SILICON** | Requires SM7150 ADSP `adsp.mdt` TZ PAS (`pas_id=1`) bring-up + GLINK `apr_audio_svc` transport for physical speaker/headset PCM DMA output. |
| **Camera (`CAM_CC`/`CCI0`/`ICP`)** | Yes (`0x0AD0_0000`, `titan_top_gdsc 0x0AD0_C1C4`, `CCI0 0x0AC4_A000`, `a5 0x0AC0_0000`) | Yes (`camera_hanoip.rs` `TITAN_TOP_GDSC` power-on + `CAM_CC_CCI0_CBCR` enable + `CCI0` probe, `services/camera.rs`, `ui/camera.rs`, QOI IndFS gallery) | `GCC_CAMERA` + `CAM_CC` + `TITAN_TOP_GDSC` + `CCI0` clock bring-up implemented (`sensor_streaming=false`) | Yes (`camera_hanoip` `1`, `services::camera` `1`, `camera` `1`, `services_host_test` `79`, `emulator_ui_test`) | **NOT VALIDATED ON SILICON** | Requires `CAMERA_ICP.elf` DSP FW + MIPI CSI rear 64MP / front 32MP sensor CCI bring-up for live viewfinder/capture. |
| **Modem / Cellular (`QMI Voice/NAS/WMS/LOC`)** | Yes (`0x8B00_0000` modem, SMEM/GLINK/QRTR) | Yes (`qcom_ipc.rs` QMI `LOC/NAS/UIM/WMS/VOICE` TX+RX, `services/{location,telephony,messaging}.rs`) | Shared QMI/QRTR TX+RX over GLINK/IPCRTR; offline fail-closed without fake RF/SIM/GPS | Yes (`qcom_ipc` `20`, `services_host_test` `86`) | **NOT VALIDATED ON SILICON** | Live MPSS TZ PAS bring-up, active USIM card, RF antenna/carrier registration, and live `QMI LOC` GNSS fix pending physical device test. |

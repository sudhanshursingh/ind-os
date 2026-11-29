# Moto G60 (`hanoip`, SM7150-AC) Display Panel & Backlight Hardware Architecture

> **Hardware Honesty & Safety Boundary (`SP-76` / `Rule N-06`):**
> Every register base, IC identifier, and precondition in this document is strictly verified against `tools/hanoip_assets/hanoip.dts`, `tools/hanoip_assets/linux_ref/gcc-sm7150.c`, `stock_dump/dmesg_clean.txt`, `stock_dump/proc_interrupts.txt`, and `kernel/src/hal/platform/`. **Zero unverified MMIO write offsets are issued blindly.**

---

## 1. Panel, DDIC & Backlight Hardware Topology (`XT2135-2`)

| Subsystem | Verified Hardware Identity | Physical Base / Bus | Stock Evidence |
|---|---|---|---|
| Display Panel | Tianma 6.78" `1080x2460` 60/90/120 Hz IPS LCD | `mdss_dsi_ctrl0 @ 0x0AE9_4000` (Video Mode) | `stock_dump/dmesg_clean.txt:69, 447` (`dsi_ili7807s_tm_678_vid_display`) |
| DDIC | Ilitek `ILI7807S` TDDI (`panel_id=0x91070501`, `bl_2bytes_enable=0`, `no_panel_on_read_support`) | `DSI_0` Video Mode (`0x0AE9_4000`), Touch on `a80000.spi` | `dmesg_clean.txt:421, 426, 1953` |
| Backlight Power / Sink | `PM6150L` WLED (`qcom,pm6150l-spmi-wled`, `wled@d800`) | SPMI Arbiter v5 (`0x0C44_0000`), SID `5`, `0x5D800` / `0x5D900` | `hanoip.dts:4446`, `dmesg_clean.txt:367` |
| LCD Bias Rails | `PM6150L` LCDB (`qcom,lcdb@ec00`: `±5.5V`, `5.65V` boost) | SPMI SID `5`, `0x5EC00` | `dmesg_clean.txt:317` |
| External I2C Backlight (`LM3697` / `KTZ8866`) | **Absent** | — | Negative check across `hanoip.dts` & `dmesg_clean.txt` |

---

## 2. Runtime DTBO #1 Ambiguity & Disambiguation Contract

Base `tools/hanoip_assets/hanoip.dts` (`343,054 B`) omits DTBO #1 (`dtbo_idx=1`), which ABL merges into runtime FDT (`536,353 B`) prior to kernel entry. Consequently:
- Stock logs prove **PM6150L WLED (`0x5D800/0x5D900`)** drives LED strings (`MaxBrightness: 4095` in SDM), while DSI panel config reports `bl_2bytes_enable=0` and `CABC` enabled.
- Whether brightness modulation is driven directly via **SPMI WLED sink registers**, via **MIPI DSI DCS `0x51` (`WRDISBV`) -> CABC PWM -> WLED**, or a hybrid MUST be read from ABL's merged runtime DTB (`kernel/src/mm/dtb.rs`: `qcom,mdss-dsi-bl-pmic-control-type`, `wled@d800`, `qcom,dispcc`).

---

## 3. Mandatory Preconditions Before Any Hardware Backlight Write

1. **Runtime DTB Inspection First:** Confirm exact DT control mode (`bl_ctrl_dcs` vs `bl_ctrl_wled`) from the ABL-merged FDT (`wled_found`, `dsi_bl_is_dcs`, `dsi_bl_is_wled`).
2. **Full TTBR1 `DEVICE_MMIO` Aperture & Clock Validation:**
   - Check BOTH `GCC_DISP_HF_AXI_CBCR` (`0x0010_B024`) AND `GCC_DISP_SF_AXI_CBCR` (`0x0010_B070`) bit 31 `CLK_OFF == 0` before reading MDSS/DSI0.
   - Verify `DSI_CTRL` (`0x0AE9_4004`) has `EN (bit 0) == 1` and `VID_MODE_EN (bit 1) == 1`.
   - For SPMI WLED: do **not** write until an SPMI v5 (`0x50000000`) channel/APID ownership table (`0x0C40_A000`, `0x0C60_0000`, `0x0E60_0000`) confirms `EE == 0` write permission and `WLED MODULE_EN == 1`.
3. **Zero DSI BTA / Never Touch TDDI Reset or Bias Rails:**
   - Never issue BTA read (`no_panel_on_read_support is set`).
   - Never clear `DSI_CTRL.EN` / `VID_MODE_EN`, never modify `LCDB @ 0x5EC00`, and never toggle TLMM `GPIO 8` (`GPIO_TP_RST`, TDDI shared with ILI7807S touch).
4. **Non-Blanking Safety Clamp (`10%..100%`):**
   - DCS 8-bit (`bl_2bytes_enable=0`): enforce `level >= 26` (`26..=255`).
   - WLED 12-bit: enforce `level >= 410` (`410..=max_level <= 4095`). Zero brightness output is prohibited.

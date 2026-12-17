# Subsystem Guide: Moto G60 (`hanoip`) HAL & Silicon Drivers (`hanoip-drivers`)

- **Purpose:** Concise Level-2 reference for SM7150 HAL resource arbitration, frozen `ILI7807S` touch, `simplefb` display & backlight, SPMI/PM6150/RPMh, `qcom_ipc` (SMEM/GLINK/QRTR/QMI/PIL), `WCN3990` SNOC Wi-Fi & SE3 BT, USB `DWC3`, `GENI I2C`, and Audio/Battery/Camera HALs.
- **Scope:** `kernel/src/hal/{traits,mod}.rs`, `kernel/src/hal/platform/*` (excl. `ufs_hanoip`/`sdhci_hanoip`/`ramoops`), `kernel/src/drivers/{qcom_ipc,rpmh,spmi,usb_dwc3,wcn3990_wifi,wifi_net,wcn3990_bt,geni_uart}.rs`.
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — MIXED (Touch/Display Scanout HW-OK; Wireless/PMIC/USB/AV Host Verified Only)`

## Authoritative Source Files & Key Symbols
- **Touch (`29e34ad` FROZEN):** [geni_spi.rs](../../../kernel/src/hal/platform/geni_spi.rs), [ilitek_tddi.rs](../../../kernel/src/hal/platform/ilitek_tddi.rs), [touch_controller_core.rs](../../../kernel/src/hal/platform/touch_controller_core.rs) (`SE6 SPI 0x0089_0000`, `90,624 B` Tag `0xB0`, `GPIO8/9`, `K58 GPIO58`).
- **Display & Panel:** [hanoip_display.rs](../../../kernel/src/hal/platform/hanoip_display.rs) (`275` L facade + `hanoip_display/{painter,boot_splash,snapshot,loop_actions,event_loop,legacy_shell}.rs`: aligned `u128` fills/copies, direct L1-cached `HardwareScreenPainter::draw_char` span writes, lazy IndFS screenshot preview hydration, cached `alloc_cpu_shadow_ram`, `2,000 us` touch SPI cooldown, `10 ms` active BT/Wi-Fi IPC slots & `250 ms` background Modem QMI poll, M1..M8/touch/pacing telemetry), [display_panel.rs](../../../kernel/src/hal/platform/display_panel.rs) (`HardwareScreenPainter`, `MdssScanoutGeometry` dual-pipe `VIG0/1`+`DMA0/1`+`LM0/1` `1080x2460` split, `WLED_CONFIG_CACHE`, `apply_display_refresh_rate`, `dfps_hw_switch=false` safety gate).
- **Resources & Probes:** [hanoip_resources.rs](../../../kernel/src/hal/platform/hanoip_resources.rs) (`12` consumers, protects touch pins, `map_mmio_pages_idempotent` delegating to `PageTableManager16K::map_mmio_range_idempotent`), [hanoip_probes.rs](../../../kernel/src/hal/platform/hanoip_probes.rs) (`TSENS`, RO probes), [hanoip_pmic.rs](../../../kernel/src/hal/platform/hanoip_pmic.rs), [hanoip_subsystems_hw.rs](../../../kernel/src/hal/platform/hanoip_subsystems_hw.rs).
- **Power & IPC:** [spmi.rs](../../../kernel/src/drivers/spmi.rs) (v5 + `@0x61` RTC), [rpmh.rs](../../../kernel/src/drivers/rpmh.rs) (`apps_rsc`/`cmd_db`), [qcom_ipc.rs](../../../kernel/src/drivers/qcom_ipc.rs) (`223` L facade + `qcom_ipc/{smem,smp2p,glink,qmi_codecs,qmi_wlfw,qrtr_router,pil_ssr,tests}.rs`: split `servreg_lookup_sent`/`wlfw_lookup_sent`/`post_hello_mask`, `2 s` offline Modem QMI lookup retries).
- **Wireless & Net:** [wcn3990_wifi.rs](../../../kernel/src/drivers/wcn3990_wifi.rs) (ICNSS/SNOC `0x1880_0000`, `32`-entry CE0..4 + `HTC_READY` reconnect), [wifi_net.rs](../../../kernel/src/drivers/wifi_net.rs) (WPA2/DHCP/DNS), [wcn3990_bt.rs](../../../kernel/src/drivers/wcn3990_bt.rs) + [geni_uart.rs](../../../kernel/src/drivers/geni_uart.rs) (SE3 HSUART), [hanoip_wireless.rs](../../../kernel/src/hal/platform/hanoip_wireless.rs) (`240` L facade + `hanoip_wireless/{coord,modem_pil,bt_bringup,wifi_bringup,modem_api,wifi_bt_api}.rs`, `32`/`8`-chunk BT TLV batches w/ `15 s` stall/`45 s` max timeout + UART diag capture, decoupled `poll_modem_background_qmi`, `25 s` stall/`45 s` max Wi-Fi timeout, live `w_ipc_diag_tuple`).
- **Buses & Media HALs:** [usb_dwc3.rs](../../../kernel/src/drivers/usb_dwc3.rs), [geni_i2c.rs](../../../kernel/src/hal/platform/geni_i2c.rs), [audio_hanoip.rs](../../../kernel/src/hal/platform/audio_hanoip.rs), [battery_hanoip.rs](../../../kernel/src/hal/platform/battery_hanoip.rs), [camera_hanoip.rs](../../../kernel/src/hal/platform/camera_hanoip.rs).

## Dependencies & Hard Rules
- **Frozen Touch (`Rule N-06`):** Do **not** alter SE6 pins `59–61` or GPIO `8/9` in `geni_spi.rs`, `ilitek_tddi.rs`, or `touch_controller_core.rs`.
- **WCN3990 Topology:** Uses Qualcomm **ICNSS/SNOC (`0x1880_0000`) + RPMh + SMEM/GLINK/QRTR/QMI/PIL** — NOT PCIe.
- **No Unverified HW Claims (`Rule N-02`):** Always consult [HARDWARE_MAP.md](../knowledge-map/HARDWARE_MAP.md) before claiming silicon validation.

## Tests & Verification
- **Tier 1:** Leaf unit tests (`rustc --edition 2021 --test kernel/src/drivers/{spmi,rpmh,qcom_ipc,wcn3990_wifi,wifi_net,wcn3990_bt,geni_uart,usb_dwc3}.rs` and `hal/platform/{display_panel,geni_i2c,hanoip_pmic,hanoip_probes,hanoip_resources,geni_spi,ilitek_tddi,touch_controller_core}.rs`).
- **Tier 2:** `services_host_test.rs` (Audio/Battery/Camera HAL tests).
- **Tier 3:** `make kernel-hanoip` + `fastboot boot target/indos-hanoip-boot.img` on Moto G60 (`ZD2225QGHM`).

## Hardware Status & Known Limitations
- **Physically Validated:** `ILI7807S` touch (`29e34ad`), `simplefb` SW scanout, `GICv3`/`PPI=18`, `APCS WDT`.
- **Pending Silicon Validation:** Backlight WLED/DCS write, SPMI/PM6150 VADC/RTC/vibrator, `TSENS`, `WCN3990` SNOC Wi-Fi & SE3 BT, MPSS/ADSP/CAM PIL/QMI/APR, USB `DWC3` CDC-ACM, `GENI I2C`; `hanoip_subsystems.rs` matrix is stale.

## Related Documents
- [HARDWARE_MAP.md](../knowledge-map/HARDWARE_MAP.md)
- [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](../../../INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md)
- [MOTO_G60_BACKLIGHT_SPEC.md](../../architecture/MOTO_G60_BACKLIGHT_SPEC.md)
- [FRAMEBUFFER_COMPATIBILITY_REPORT.md](../FRAMEBUFFER_COMPATIBILITY_REPORT.md)

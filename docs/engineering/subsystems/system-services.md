# Subsystem Guide: Kernel System Services (`services`)

- **Purpose:** Concise Level-2 reference for the `#![forbid(unsafe_code)]` kernel service layer mediating between HAL/platform drivers, IndFS persistence, and `kernel/src/ui/` apps (`NAE` Tracks A–D).
- **Scope:** `kernel/src/services/*` (`12` `.rs` files).
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — IMPLEMENTED & HOST VERIFIED (Uncommitted Dec 6 Work)`

## Authoritative Source Files & Key Symbols
- [services/mod.rs](../../../kernel/src/services/mod.rs): Module boundary enforcing `#![forbid(unsafe_code)]` and zero raw MMIO outside `hal`/`drivers`.
- [services/alarm.rs](../../../kernel/src/services/alarm.rs): `probe_rtc_alarm_hardware`, `sync_rtc_alarm_hardware` (PM6150 `@0x61` RTC alarm).
- [services/audio.rs](../../../kernel/src/services/audio.rs) (`1,029` L): `parse_wav_header`, `decode_wav_pcm_stereo_slice`, `sync_policy`, shared 48 kHz PCM ring & focus arbitration.
- [services/battery.rs](../../../kernel/src/services/battery.rs): `update_from_readings`, `refresh_from_hardware`, `snapshot`.
- [services/camera.rs](../../../kernel/src/services/camera.rs): `capture_photo_with`, `capture_diagnostic_pattern_with`, `refresh_hardware_status`.
- [services/location.rs](../../../kernel/src/services/location.rs): `request_fix_for_app`, `update_hardware_probe` (opt-in per-app GNSS).
- [services/messaging.rs](../../../kernel/src/services/messaging.rs): `pack_gsm7_septets`, `update_from_modem` (`QMI WMS`).
- [services/music.rs](../../../kernel/src/services/music.rs): `scan_indfs_media`, `step_playback`.
- [services/net.rs](../../../kernel/src/services/net.rs): `NetworkReachability`, `ConnectivitySummary`, `refresh_from_hardware`.
- [services/pkgmgr.rs](../../../kernel/src/services/pkgmgr.rs): `is_protected_system_path`, `build_signed_repo_ipk`, `verify_ipk_bundle` (SHA-256 + HMAC-SHA256 `.ipk`).
- [services/screenshot.rs](../../../kernel/src/services/screenshot.rs): `capture_from_pixel_reader`, `capture_from_kernel_surface`, `hydrate_preview_from_indfs` (QOI/BMP24 IndFS extents + static `144x328` RGB565 `PREVIEW_SLAB` cache).
- [services/telephony.rs](../../../kernel/src/services/telephony.rs): `TelephonyHardwareStatus`, `ModemRegStatus`, `SimSlotStatus` (`QMI Voice/NAS/UIM`).

## Dependencies & Invariants
- **Upstream:** `drivers/{spmi,wcn3990_wifi,wcn3990_bt}`, `hal/platform/{audio_hanoip,battery_hanoip,camera_hanoip,hanoip_pmic,hanoip_wireless}`, `fs/persist`, `audit/sha256`, `ui/*` models.
- **Downstream:** `hal/platform/hanoip_display.rs`, `tools/services_host_test.rs`.
- **Invariants:** Zero `unsafe` (`Rule N-04`), honest fail-closed hardware unavailability (`Rule N-02`), protected OS paths in `pkgmgr.rs`.

## Tests & Verification
- **Tier 1/2:** `rustc --edition 2021 --test tools/services_host_test.rs -o /tmp/t_svc && /tmp/t_svc` (`87` checks across services + HALs + IndFS recovery), `python3 ci/check_zero_ambient_authority.py`.

## Hardware Status & Known Limitations
- **Host + QEMU IndFS Verified:** Codec/PDU/QOI/HMAC/IndFS logic passes in host tests.
- **Known Limitations:** Live physical telemetry awaits Moto G60 silicon validation of PM6150 VADC/RTC, LPASS/ADSP audio DMA, MPSS QMI Voice/WMS/LOC, and `CAMERA_ICP.elf`.

## Related Documents
- [FEATURE_REGISTRY.md](../knowledge-map/FEATURE_REGISTRY.md)
- [HARDWARE_MAP.md](../knowledge-map/HARDWARE_MAP.md)
- [TEST_REGISTRY.md](../knowledge-map/TEST_REGISTRY.md)

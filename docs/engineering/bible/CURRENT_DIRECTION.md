# Ind OS Current Technical Direction & Canonical Living Specification

- **Purpose:** Canonical Level 1 Living Bible summary stating what is permanently established, what is actually implemented today, what is planned next, and what awaits Founder/Gate decisions.
- **Scope:** Authoritative architectural & operational direction of `/Users/dhan/IndOS` as of `2026-12-06` (`HEAD` `72d24a6` + Dec 5–6 working tree).
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — CANONICAL LEVEL 1 DIRECTION`
- **Relevant References:**
  - [INDEX.md](file:///Users/dhan/IndOS/docs/engineering/INDEX.md)
  - [BIBLE_RECONCILIATION.md](file:///Users/dhan/IndOS/docs/engineering/bible/BIBLE_RECONCILIATION.md)
  - [ARCHITECTURAL_DECISIONS.md](file:///Users/dhan/IndOS/docs/engineering/bible/ARCHITECTURAL_DECISIONS.md)
  - [ROADMAP.md](file:///Users/dhan/IndOS/docs/engineering/bible/ROADMAP.md)

---

## 0. IND OS DEVELOPMENT EXECUTION AUTHORIZATION (`CR-EXEC-001`, 2026-12-06)

Effective immediately, **Ind OS Development Execution Authorization** supersedes administrative phase-gate lockstep and single-track freezes (`Rule N-07`, `G0`–`G12` sequential gating, pre-G10 formal/external audit prerequisites, `Rule N-14` multi-signer pause, and obsolete `PEN-*` stalls) so engineering can advance continuously across independent hardware and native-application tracks on the physical Moto G60 (`hanoip`):

- **Waived Procedural Blockers:** `G9`/`G9.5`/`G10` ratification gates do not block `Phase 9` drivers or `Phase 11` apps; unratified external dependencies (`SP-68` human trial, external security audit, Coq/Lean proofs, `PEN-007` HSM, `PEN-008` LLM weights, `DEC-004` `rustls` linkage) do not halt independent hardware/UI work. See the complete Classes A–D inventory in [BIBLE_RECONCILIATION.md §4](file:///Users/dhan/IndOS/docs/engineering/bible/BIBLE_RECONCILIATION.md).
- **Retained Engineering Safeguards (Non-Negotiable):** Memory safety & `0 unsafe` UI/services, `INV-COMP-002` zero-heap rendering, `Rule N-04` (`INV-SEC-001` zero ambient authority & `AIS–ENF`), `Rule N-05` (`ConsentBroker`), `Rule N-06` (`ILI7807S` frozen touch files, Slot B recovery, GPT partition-scoped UFS writes `INV-UFS-JRN-003`), IndFS WAL + CRC32C storage integrity, protected OS paths & `.ipk` SHA-256+HMAC verification, clean HAL/service boundaries, and `Rule N-02`/`N-13` honest evidence labels.
- **Definition of Success:** Real, full-viewport (`1080×2460`) working features validated cleanly on host, QEMU, and non-destructive `fastboot boot` on Moto G60 `ZD2225QGHM` — never UI mockups or artificial completion labels.

---

## 1. Established & Non-Negotiable Foundation

Ind OS's ideological and architectural constitution remains completely unchanged:
1. **Pure From-Scratch Sovereignty (`DEC-001`, `Rule N-01`, `PEN-013 Option c`):** Custom Rust (`no_std`, zero external crates in TCB) hybrid microkernel (`IndK`), custom `userspace/` crates, zero Android/Linux/POSIX compatibility layers, and assembly restricted strictly to AArch64 boot/vector/context boundaries (`DEF-002`).
2. **Privacy, Security & User Agency (`Rule N-04`, `N-05`, `REQ-SEC-001`):** Capability-based isolation with monotonic attenuation and cascading revocation, default-deny ENF policy engine, tamper-evident SHA-256 audit log, and non-spoofable isolated consent surfaces (`ConsentBroker` + `ui_bridge.rs`).
3. **Advisory On-Device AI (`DEC-002`, `AIS–ENF` Separation):** `AIS` runs unprivileged in userspace (`userspace/ais/`) and proposes typed actions only; ENF/Capabilities/User Consent decide execution.
4. **Target Product Principles:** Privacy-first, security-focused, ad-free, offline-first, native-app-first, globally accessible (multilingual + Indic), responsive/zero-bloat, and hardware-honest (`Rule N-02`, `N-13`, `N-06` Recovery before Risk).

---

## 2. Current Reality (What Exists and Works Today)

### A. Core Kernel, Memory & Security Spine
- **Dual-Granule AArch64 MMU:** `16 KiB` kernel pages (`TTBR1_EL1`) + `4 KiB` user pages (`TTBR0_EL1`), DTB-driven `no-map` preservation, and `256 MiB` safe DRAM bootstrap cap proven on QEMU `virt` and Moto G60 `mmudiag`.
- **Full Security Spine:** IPC endpoints/notifications, capability namespaces, ENF policy engine, SHA-256 audit chain, `ConsentBroker`, `ui_bridge.rs` (`DEBT-03` fix), `redteam` probes, and `SP-116..118` bounded verification models (`formal_models.rs`).
- **IndFS Persistence:** Crash-consistent WAL filesystem (`IndFS` + `fsck` + `crc32c`) unified under `fs/persist.rs` backing both `VirtIO-BLK` (QEMU `Stage 160`) and `UFSHCI 2.1` (Moto G60).

### B. Moto G60 (`hanoip`, SM7150) Physical Status vs New Driver Code
- **Physically Validated on Moto G60 `ZD2225QGHM`:**
  - Kryo Core 0 EL1h RAM boot + APCS Watchdog disarm (`SP-72`/`73`).
  - Dual-granule MMU diagnostics (`mmudiag`) & SM7150 DTB memory exclusions (`SP-70B`).
  - Read-only GICv3 identification, NS Group 1 activation & `PPI=18` 100 Hz timer (`SP-71CD`).
  - `simplefb` `1080×2460` 32bpp `NORMAL_NC` CPU software scanout (`SP-76/77` pre-CR-UX-002 baseline).
  - **Frozen `ILI7807S` TDDI Operational Touch (`29e34ad`)** over SE6 SPI + DMA1 CRC + GPIO9 + K58 side buttons (`SP-78/79`).
  - **Slot A (`boot_a`+`vendor_boot_a`) Persistent UFS Boot CLOSED (`c98fa6d`, `2026-11-30`)** with GPT partition-scoped RW on `indos_persist`/`kpan`/`last_parti*`.
- **Implemented & Host-Tested (Physical Silicon Validation Pending):**
  - Committed (`deeaa60..72d24a6`): SPMI Arbiter v5 (`spmi.rs`), RPMh (`rpmh.rs`), SMEM/SMP2P/GLINK/QRTR/QMI WLFW/TZ PAS PIL (`qcom_ipc.rs`), **WCN3990 ICNSS/SNOC Wi-Fi** (`wcn3990_wifi.rs`) + WPA2-PSK/DHCP/DNS (`wifi_net.rs`), **WCN3990 SE3 HSUART Bluetooth** (`wcn3990_bt.rs` + `geni_uart.rs`), RO FAT32 firmware extraction (`vfat_ro.rs`), async `hanoip_wireless.rs`.
  - **Uncommitted Working Tree (`2026-12-05..06`, `REQUIRES REVIEW`):** USB DWC3 CDC-ACM (`usb_dwc3.rs`), PM6150 PMIC/PON/VADC/Vibrator (`hanoip_pmic.rs`), GENI I2C0..2 (`geni_i2c.rs`), SDHCI2 RO (`sdhci_hanoip.rs`), RO EXT4 firmware reader (`ext4_ro.rs`), `hanoip_resources.rs`, `hanoip_subsystems_hw.rs`.

### C. Dual Execution Model & Native UX / Apps
- **QEMU `virt`:** Executes genuine `EL0` multi-daemon userspace (`initd`, `devmgr`, `logd`, `uxd`, `testsuite`) via frozen syscalls `0..15` (`Stages 152..155`).
- **Moto G60 `hanoip`:** Runs interactive `EL1h` loop (`hanoip_display.rs`) rendering `kernel/src/ui/`.
- **Active Native Apps & System Services (NAE Programme, Sprints A–D):**
  - Core system services (`kernel/src/services/`): `battery` (`PM6150` SPMI VADC/SMB5 telemetry & alert hysteresis), `audio` (shared 48 kHz PCM ring, focus coordination, WAV/FLAC decoders, routing), `alarm` (`PM6150` RTC wake probes, Snooze/Dismiss, Lock Screen alert, persistence), `screenshot` (synchronized framebuffer QOI/BMP24 IndFS extents + Gallery + non-conflicting shortcuts), `location` (`QMI LOC 0x0010` + per-app opt-in permissions), `net` (Wi-Fi IPv4/DHCP + BT HCI readiness), `telephony` (`QMI Voice/NAS/UIM/DMS`), `messaging` (`QMI WMS 0x0005` + 3GPP TS 23.040 GSM-7 PDU), `music`, `pkgmgr` (`.ipk` SHA-256 + keyed HMAC-SHA256 + protected OS path enforcement), and `camera` (`CAM_CC` / `TITAN_TOP_GDSC` / `CCI0` HAL + Location geotag + QOI IndFS gallery).
  - Native UI applications (`kernel/src/ui/` + `ui/shell/`): **Clock (Alarms/Stopwatch/Timer)**, **Calculator**, **Calendar**, **Contacts (.vcf)**, **Notes**, **Screenshots Gallery**, **Music Player**, **Phone/Dialer**, **Messages**, **Ind Store**, and **Camera** — all keeping `#![forbid(unsafe_code)]`, zero heap allocation, and honest hardware availability boundaries (`Rule N-02`). Meanwhile, `userspace/ux/` holds EL0 `uxd` plus `7` unlinked Phone/Messages draft modules.

---

## 3. Planned Direction & Immediate Priorities

1. **Review, Commit & Silicon-Validate Recent Drivers (Near-Term P0 Hardware Track):**
   - Audit Dec 5 working-tree drivers/refactors (`CR-UX-002`, `usb_dwc3`, `hanoip_pmic`, `geni_i2c`, `sdhci_hanoip`, `ext4_ro`, `ui/shell/`) via `make check`, host suites, and clean commits (`Rule N-10`).
   - Run controlled `fastboot boot` validation (`Rule N-06`/`N-11`) on Moto G60 `ZD2225QGHM` to capture live physical logs for: `CR-UX-002` boot animation, SPMI/PM6150 VADC/RTC, USB CDC-ACM gadget enumeration, `WCN3990` SNOC Wi-Fi association/DHCP, `WCN3990` SE3 BT inquiry, and `display_panel` DSI/WLED backlight write (`MOTO_G60_BACKLIGHT_SPEC.md`).
2. **Consolidate Dual Runtime & Security Parity:**
   - Re-verify `DEBT-03` (`ui_bridge.rs`) and `ui/shell/` physically on `hanoip` (`DEBT-02`).
   - Plan EL0 `initd`/`uxd` + SMP multi-core bring-up on `hanoip` (`DEBT-05`), and update stale `hanoip_subsystems.rs` (`MATRIX-HW-001`) + docs.
3. **Middleware, Apps & Hardening:**
   - Integrate genuine external audited `rustls` into `userspace/net/` (`DEC-004`).
   - Resolve `PEN-008` open-weights model integration for `userspace/ais/`.
   - Complete physical silicon validation on `hanoip` for NAE Sprints A–D (`PM6150` fuel gauge/charger/RTC wake, `WCN3990` Wi-Fi DHCP & BT audio, `MPSS` QMI Voice/WMS/LOC with active SIM/RF, `LPASS/ADSP` PCM DMA, and `CAMERA_ICP.elf` / MIPI CSI sensor bring-up) and remaining Tier 2 apps (`Browser` per `PEN-APP-008`, `Weather`, `Recorder`).
   - Prepare external TCB audit & formal proofs for true Gate `G10` closure (`SP-119..126`).

---

## 4. Critical Open Decisions Requiring Founder / Governance Action

- **Formal CR Ratification (`CR-UX-002`):** Confirm Dec 5 *"From Zero to Infinity"* / `MidnightZero` shift as permanent replacement for `DEF-UX-002` & Gaja mascot (`PEN-UX-002`).
- **Gpu Strategy (`PEN-004`):** Continue CPU `simplefb` SW scanout vs pursue Adreno 618 clean-room driver (`SP-76..77` / `G9`).
- **AIS Weights (`PEN-008a/b/c` & `PEN-009`):** Select concrete on-device open-weights model family and quantization profile (`REQ-AI-112`).
- **SM7150 Audio/Modem Blob & Hardware Scope (`R-21`, `PEN-APP-*`):** Confirm modem PIL / cellular voice & camera bring-up priorities on `hanoip`.
- **Bible Metadata Cleanup (`DEBT-12`):** Decide whether to issue a Bible `CR-CLARIFICATION` patching §21.5/§26/§27.1 or treat this `docs/engineering/bible/` set as the formal Living Bible successor.

# Ind OS Living Roadmap (`G0` – `G12`, Phase 9 & Phase A)

- **Purpose:** Canonical Living Roadmap classifying every programme phase, hardware track, and product milestone using honest empirical categories (`Completed | In progress | Next priority | Planned | Blocked | Deferred`) without fabricating calendar dates or masking hardware gaps.
- **Scope:** Reconciles Bible `§8` / `§19` (`SP-00..SP-184`, `G0..G12`) with [UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md), commits `deeaa60..72d24a6`, and Dec 5–6 working-tree state.
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — LIVING PROGRAMME ROADMAP`
- **Relevant References:**
  - [CURRENT_DIRECTION.md](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md)
  - [FEATURE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/FEATURE_REGISTRY.md)
  - [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md)
  - [UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md)

---

## 1. Completed Milestones *(Verified by Host/QEMU CI or Accepted Physical Device Evidence)*

| Track / Gate | Sprints | Completion Scope & Empirical Anchor |
|---|---|---|
| **Phases 0 – 4 (`G0`–`G4` Core)** | `SP-00`–`SP-31` | From-scratch IndK microkernel, Dual-Granule `16K`/`4K` MMU, INDBIN loader, Security Spine (IPC/Caps/ENF/SHA-256 Audit/`ConsentBroker`), VFS/`IndFS` WAL, Driver Framework, SMP, Telemetry, HAL conformance — **Host + Docker QEMU Verified** (`evidence/G0..G4/`). *(Historical note: G0 retrospective signature minuted in `gate-G0-dec001-review.md`; `DEBT-07` unsafe comments backlog tracked separately.)* |
| **Phase 5 (`G5` EL0 Userspace & Dev OS)** | `SP-32`–`SP-40` | `libindus`, `initd`, `devmgr`, `logd`, `store`, `shell`, `edit`, `testsuite` running in real **EL0 QEMU** (`Stage 152..155`, `DEBT-05` QEMU closure `c70de6d`), `package_developer_os.sh` — **Host + QEMU Verified**. |
| **Phases 6 – 7 (`G6`–`G7` AIS & Net Models)** | `SP-41`–`SP-59` | `userspace/ais` (`SP-41..50`) + `userspace/net` (`SP-51..59`) + `consent/ui_bridge.rs` (`DEBT-03` remediation) — **Host + QEMU Verified**. *(See Blocked/Planned below for live `rustls` link, HSM, and real AI weights.)* |
| **`SP-70B..73` Core `hanoip` Bring-Up** | `SP-70`–`SP-73` | Moto G60 `ZD2225QGHM` RAM boot, `256 MiB` DTB `no-map` layout, `mmudiag`, APCS WDT disarm, GICv3 NS Grp1 + `PPI=18` 100 Hz timer — **Physically Validated on Moto G60**. |
| **`SP-78..79` Touchscreen Operational Baseline** | `SP-78`–`SP-79` | `ILI7807S` TDDI (`SE6 SPI`, `90,624 B` Tag `0xB0` IRAM FW, `DMA1` CRC, `GPIO9` + `K58`) — **Physically Validated & FROZEN (`29e34ad`)**. |
| **`SP-74..75` P0 Storage & Persistent Boot (`c98fa6d`)** | `SP-74`–`SP-75` | SM7150 `UFSHCI 2.1` + DTBO PHY + GPT partition-scoped RW (`indos_persist`/`kpan`/`last_parti*`) + `IndFS` — **Physically Closed (`2026-11-30`, Moto G60 Slot A) + QEMU Verified (`Stage 160`)**. |
| **Phase A Native Apps (`SP-119`, `143`, `158`, `139`)** | Phase A `1–3` + `Contacts` | Clock, Calculator, Calendar (`IndFS` persistent), and Contacts (`.vcf` + `IndFS`, commit `a879110`) implemented and verified in host tests (plus QEMU/RAM-boot for `119/143/158`). |

---

## 2. In Progress *(Active Code Exists; Validation / Consolidation Ongoing)*

- **Uncommitted Dec 5 Working-Tree Consolidation & Verification:**
  - `CR-UX-002` Official Boot Identity (`MidnightZero` theme, *"From Zero to Infinity"* sparse-RLE animation, `font_data.rs`, modular `kernel/src/ui/shell/` 10-submodule split).
  - Working-tree silicon drivers: `usb_dwc3.rs`, `hanoip_pmic.rs`, `geni_i2c.rs`, `sdhci_hanoip.rs`, `ext4_ro.rs`, `hanoip_resources.rs`, `hanoip_subsystems_hw.rs`.
  - **Status:** Compiled/unit-tested in working tree; requires clean review, commit splitting (`Rule N-10`), and on-device Moto G60 verification.
- **Product Completion, Fullscreen UX Recovery & QMI/HAL Completion (`CR-EXEC-001`, Dec 6 working tree):**
  - Unblocked continuous hardware execution under [CURRENT_DIRECTION.md](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md) (`CR-EXEC-001`), preserving all security/safety/honesty/recovery invariants (`Rule N-01..06, N-08..10, N-13`).
  - Recovered true `1080×2460` fullscreen rendering across all `24` `ShellScreen`s and `12` Settings categories (`viewport_span_h`, zero blank lower half-screens), removed consumer dev/test clutter and chipset jargon (`SimulateAppFault`, diagnostic-pattern capture button, test-SMS injector, raw protocol strings), and fixed Wi-Fi/BT coordinator starvation & 12 s timeout deadlines (`hanoip_wireless.rs`).
  - Advanced SM7150 hardware drivers: fixed `battery_hanoip.rs` PM6150 ADC5 `BAT_THERM` register offsets (`0x44`/`0x46`/`0x47`), added live GLINK/QRTR TX paths for `QMI_LOC_START_REQ_V02`, `QMI_NAS_GET_SIGNAL_INFO_REQ_V01`, `QMI_VOICE_DIAL/END_CALL`, and `QMI_WMS_RAW_SEND_REQ_V01` (`qcom_ipc.rs`), and wired `services/{location,telephony,messaging}.rs` + `hanoip_display.rs` (continuous polling when WLFW online).
  - **Status:** Compiled cleanly for QEMU + `hanoip` (`target/indos-hanoip-boot.img`) and verified via host test suites (`qcom_ipc` 17, `services_host_test` 78, `emulator_ui_test` 122, `security_spine_ui_test` 53); physical Moto G60 validation awaits USB attachment (`ZD2225QGHM` not connected during this run).
- **SM7150 Wireless, IPC & Power Drivers (`deeaa60..72d24a6` -> Physical Silicon Validation):**
  - `spmi.rs`, `rpmh.rs`, `qcom_ipc.rs` (`SMEM`/`SMP2P`/`GLINK`/`QRTR`/`QMI`/`PIL`), `wcn3990_wifi.rs` (**ICNSS/SNOC**), `wifi_net.rs` (`WPA2/DHCP/DNS`), `wcn3990_bt.rs` (`SE3 HSUART`), `hanoip_wireless.rs`, `ui/connectivity.rs`.
  - **Status:** Implemented & unit-tested on host (`50+` unit tests); physical Moto G60 radio/PIL/association logs **not yet captured**.
- **Display & Backlight (`SP-76..77` / Sprint 8):**
  - `simplefb` SW scanout physically proven (`2026-11-28`); `display_panel.rs` DSI DCS `0x51` / PM6150L WLED classification & Settings brightness slider landed, physical backlight HW write **unverified**.
- **Phase 9.5 Perf & Phase 8 Usability Debt (`G8`/`G9.5`):**
  - Automated emulator (`59` + `132` tests), Indic glyphs (`d074049`), and QEMU `Stage 154` profiler complete; physical Moto G60 timings and human usability testing (`SP-68`) incomplete.

---

## 3. Next Priority *(Immediate Sequence After Current In-Progress Closure)*

1. **Audit, Commit & Run Hardware Acceptance on Dec 5–6 Drivers:**
   - Flash/RAM-boot (`fastboot boot`) test image to `ZD2225QGHM` (`Rule N-06`/`N-11`) and archive real physical logs for: `CR-UX-002` splash, SPMI PM6150 VADC/RTC/vibrator, `TSENS` live thermal read, `USB DWC3` CDC-ACM host enumeration, `WCN3990` SNOC Wi-Fi scan/association + DHCP, `WCN3990` SE3 BT HCI init/scan, and `display_panel` backlight write.
2. **Re-Verify `DEBT-03` & Modular `ui/shell/` on Moto G60 (`DEBT-02`)** and update `hanoip_subsystems.rs` (`MATRIX-HW-001`) to match actual Slot A UFS RW & implemented drivers.
3. **Device `EL0` Userspace & SMP Bring-Up (`DEBT-05` HW Side + `SP-73+`):**
   - Port multi-core PSCI secondary CPU wake-up, `6 GiB` DRAM expansion (respecting SM7150 `no-map`), and real `EL0` `initd`/`uxd` launch onto physical Moto G60 (`hanoip`), completing true Gate `G9` hardware criteria (10x reproducible cold boots + endurance soak).
4. **Link Vetted External `rustls` into `userspace/net/` (`DEC-004`/`DEF-004`)** and wire real `PM6150` QPNP RTC (`DEBT-13`) for Moto G60 system time.

---

## 4. Planned *(Committed Programme Work Not Yet Implemented)*

- **Remaining SM7150 Peripheral Enablement (`SP-89..95`):**
  - LPASS / WCD9385 / AW882xx real PCM audio playback & capture (`SP-91` currently UI gate + I2C probe only).
  - IMU / ALS / Proximity / Magnetometer sensors via QUP/SSC/SLPI.
  - Camera ISP (`CAM CC/CCI`) & hardware capture pipeline (`REQ-APP-CAM-*`).
  - SM7150 Modem PIL cellular voice/SMS path (`SP-132..138` prerequisites).
- **On-Device AIS Model Integration (`SP-96..103`, `REQ-AI-112`):**
  - Populate open-weights runtime upon resolving `PEN-008`, build `IndHardwareProfile` daemon, and measure real SM7150 NEON sustained thermal envelope (`REQ-PERF-106`).
- **Workspace Decoupling (`REQ-ARCH-101`) & Unsafe Debt Cleanup (`DEBT-07`):**
  - Decouple standalone `indk-core` crate; annotate legacy `unsafe` tokens with `// SAFETY:` proofs.
- **Phase 11 Tier 1 & Tier 2 Applications (`SP-127..170`, Gate `G11`):**
  - Wire cross-app Intents/Clipboard/Share/Search IPC, activate Phone & Messages from draft models once telephony HAL exists, implement Browser (`PEN-APP-008` WebKit + `dav1d`/`libvpx`), Gallery, Camera, Music, Weather, and Recorder, then run 15+ human usability & a11y trials (`SP-167..170`).
- **Phase 12 Beta Cohort, SDK & v1.0 Stable (`SP-171..184`, Gate `G12`).**

---

## 5. Blocked *(Cannot Advance Until External Action or Upstream Gate)*

| Item | Gate / ID | Blocker |
|---|---|---|
| **Gate `G10` Closure & Security Audit (`SP-119..126`)** | `G10` | Blocked on contracting an **external third-party TCB security audit**, running multi-week external red-team campaign, provisioning physical HSMs (`PEN-007`), and producing machine-checked formal proofs beyond `formal_models.rs` (`SP-116..118`). *(Note: Bible `§26` heading claiming `G10` activated is formally disputed/superseded by `v1.1.1.1` & `UPDATED_SPRINT_STATUS.md`.)* |
| **True Cellular Telephony & SMS Apps (`SP-132..138`)** | `G11` | Blocked on verified SM7150 Modem PIL, QMI Voice/WMS/UIM runtime validation (`qcom_ipc.rs`), and public blob licensing review (`R-21` / Bible `§14.3` & `§15.5`). |
| **Live AIS Voice Intent Execution (`SP-49`, `SP-96..103`)** | `G9` / `G11` | Blocked on Founder resolution of `PEN-008a/b/c` (model weights selection). |
| **Gate `G8` / `G11` Human A11y Sign-Off (`SP-68`, `SP-168`)** | `G8` / `G11` | Requires real 15+ external human participants (screen-reader, magnification, switch-access users). |

---

## 6. Deferred *(Explicitly Postponed by Founder / Bible Decision)*

- **Tier 3 Applications (`Bible Appendix D` & `PEN-APP-001..005`):** Maps/Turn-by-Turn Navigation (`PEN-APP-001` — browser fallback), Native Banking/UPI (`PEN-013 Option c` — web/browser fallback), Native Email (`PEN-APP-004`), Podcasts, Third-Party App Store (`PEN-APP-005`), plus `Face Unlock` (`PEN-APP-007`), `RCS` (`PEN-APP-009`), Camera AR filters (`PEN-APP-010`), Graphing calculator (`PEN-APP-011`), Browser extensions (`PEN-APP-012`), Calendar cloud sync (`PEN-APP-013`), Gallery face clustering (`PEN-APP-015`).
- **GPU Hardware Acceleration (`PEN-004`):** Soft-deferred onto `simplefb` CPU SW scanout during core bring-up pending Founder decision on Adreno 618 driver investment.
- **Hexagon CDSP Offload (`MATRIX-HW-001`):** Out of scope (`OutOfScopeRuleN01`) under clean-room `Rule N-01`.
- **Android / Linux / POSIX App Compatibility (`PEN-013 Option c`):** **Permanently excluded** by binding Founder directive.

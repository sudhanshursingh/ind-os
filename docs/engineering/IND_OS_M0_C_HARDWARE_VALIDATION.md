# IND OS — M0-C Physical Hardware Validation Report (`ZD2225QGHM`)

- **Date:** `2026-12-12 05:54 IST`
- **Task:** `M0-C` — Physical Moto G60 Display, Touch & Brightness Validation (`HW-G0`)
- **Git HEAD:** `main` @ `81d3e0517d0ee95eedbc29f93a8ad2731b32879b` (preserving `M0-A` / `M0-B` `telephony.rs` fix, pre-existing working tree, `29e34ad` frozen touch drivers, and `c98fa6d` UFS protection)
- **Overall Physical Status:** **`BLOCKED`** — Motorola Moto G60 (`ZD2225QGHM`) was **not connected** to the host macOS USB bus in `fastboot` or `adb` mode during this session. Per hardware honesty rules, **zero physical tests are marked `PASS`**.

---

## 1. Host Environment, Image & Device Detection Evidence

### A. Candidate Boot Image Built After `M0-B`
- **Command:** `make kernel-hanoip`
- **Image Path:** `target/indos-hanoip-boot.img` (plus `indos-hanoip-boot-v3.img`, `indos-hanoip-vendor_boot.img`)
- **Size:** `3,051,520 bytes` (`2.91 MB`)
- **SHA-256:** `75943b50a826bd0b7e4c501aebcd85aa834eca97aae7ffb63aaed6e4dd5b8368`
- **Link Geometry (`target_hanoip`):** Kernel `0x80080000..0x80400000` (`2,703,360 B`), DTB `0x81F00000..0x81F54000` (`343,054 B`, magic `0xd00dfeed`).

### B. Device Detection Probes Executed (`macOS` host)
- `/Users/dhan/Downloads/platform-tools/fastboot devices -l` → *(empty — `0` fastboot devices)*
- `/Users/dhan/Downloads/platform-tools/adb devices -l` → *(empty — `0` adb devices)*
- `ls /dev/cu.*` → `/dev/cu.Bluetooth-Incoming-Port`, `/dev/cu.debug-console` *(no USB serial/modem node)*
- `system_profiler SPUSBDataType` → No Motorola / Qualcomm / Fastboot / Android USB device attached.

> [!IMPORTANT]
> Per M0-C Section 3, because `ZD2225QGHM` could not be detected on the USB bus for non-destructive `fastboot boot target/indos-hanoip-boot.img`, physical execution stopped here without attempting any partition, flashing, or destructive action.

---

## 2. Mandatory 9-Item M0-C Result Matrix

*Status taxonomy strictly enforced: **`PASS`** (Physically verified) | **`FAIL`** (Physically failed) | **`UNVERIFIED`** (No evidence yet) | **`BLOCKED`** (Device absent).*

| # | Required Area | Physical Status | Host / Static Evidence Only *(Not a Substitute for Silicon)* | Blocker / Missing Physical Evidence |
| :---: | :--- | :---: | :--- | :--- |
| **1** | **Full-screen display utilization** | **`BLOCKED`** | `display_panel.rs` defines `1080x2460` active geometry (`HANOIP_PANEL_V_ACTIVE=2460`), shadow FB, and scanout stride checks (`5/5` host unit tests pass). | Requires physical visual check on `ZD2225QGHM`: zero bottom void, zero clipping, zero mid-screen cutoff. |
| **2** | **Panel resolution (`1080x2460`)** | **`BLOCKED`** | `DISPLAY_PANEL_REPORT::empty()` defaults `panel_w=1080, panel_h=2460`; actual hardware MDSS VIG/LM/INTF probe runs only on boot (`main.rs`). | Requires reading `Display Lab` / `DISPLAY_PANEL_REPORT` on live `ZD2225QGHM`. |
| **3** | **Refresh rate (`60/90/120 Hz` DFPS)** | **`BLOCKED`** | `display_panel.rs:458-518, 623` classifies `60/90/120 Hz` (`v_total` `5040/3360/2520`) while defaulting `target_refresh_hz=120`; hardware DFPS switch not proven active. | Requires live readout of `DISPLAY_PANEL_REPORT.detected_hw_hz`, `panel_v_total`, and `measured_vsync_us` on `ZD2225QGHM`. |
| **4** | **Rendering stability** | **`BLOCKED`** | `emulator_ui_test` (`155/155`) and `make perf-check` (`3/3`) verify host compositor zero-heap & damage logic. | Requires physical swipe/scroll stress on `ZD2225QGHM` confirming zero Quick Panel rectangular tearing, flicker, or stale regions. |
| **5** | **Touchscreen coverage (edges/corners)** | **`BLOCKED`** | Frozen `29e34ad` drivers (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`) intact (`0 B` diff); host Dec 8 coordinate mapping tested in `emulator_ui_test`. | Requires live `TouchTest` strokes across all 4 borders/corners, diagonals, and Quick Panel drags on `ZD2225QGHM`. |
| **6** | **Touch coordinate accuracy & latency** | **`BLOCKED`** | Host tests check `y->2459` bounds cleanly. Single-finger UI ingest still drops multi-touch (`DEF-P0-19`). | Requires live finger-to-cursor alignment, rotation (if active), Settings/Store slow scroll, and dropped-event check on `ZD2225QGHM`. |
| **7** | **Brightness stability (`~2s` post-click + `60s` idle)** | **`BLOCKED`** | Host `emulator_ui_test` brightness test passes. | Requires `ZD2225QGHM` physical **Test A** (`5 s` wait after dark UI taps, `0` ~2 s drop), **Test B** (`60 s` static idle), and **Test C** (dark ↔ light transitions). |
| **8** | **CABC (`0x55 0x00` & `WLED5` routing)** | **`BLOCKED`** | [`display_panel.rs:1365-1408`](file:///Users/dhan/IndOS/kernel/src/hal/platform/display_panel.rs#L1365-L1408) sends DCS `0x55 0x00` (with retry guard `should_attempt_panel_cabc_disable`) and clears PM6150L `WLED5_SINK_MOD_{A,B}_SRC_SEL_REG` CABC bits (`5/5` unit tests). DCS readback is unsupported on video panel (`no_panel_on_read_support`); `DSI_CMD_DMA_CTRL_FROM_FB_BIT` (`BIT(28)`) behavior unconfirmed on silicon. | Requires **Test D** observation + `DISPLAY_PANEL_REPORT` panel status / `last_wled_raw` / `last_dcs_val` trace from `ZD2225QGHM`. |
| **9** | **Overall `HW-G0` Acceptance** | **`BLOCKED`** | Host prerequisites ready cleanly (`M0-A`/`M0-B` complete, image built). | Device `ZD2225QGHM` not connected; physical `fastboot boot` validation pending user hardware attachment. |

---

## 3. Host Regression & Preservation Verification (Completed Post-`M0-B` Build)

All checks ran directly after rebuilding `target/indos-hanoip-boot.img` with **zero source edits during `M0-C`**:
- `make kernel-hanoip`: **PASS** (`target/indos-hanoip-boot.img` = `3,051,520 B`, SHA-256 `75943b50...d5b8368`).
- `make check`: **PASS** (`0` errors across `aarch64-indk` QEMU, `aarch64-indk` `hanoip_hw`, `devmgr`, `testsuite`).
- `make perf-check`: **PASS** (`3/3` SP-67 tests + `userspace/ux` `aarch64` check).
- `rustc --edition 2021 --test kernel/src/hal/platform/display_panel.rs`: **PASS** (`5 passed; 0 failed`).
- `rustc --edition 2021 --test tools/services_host_test.rs --test-threads=1`: **PASS** (`88 passed; 0 failed`).
- `rustc --edition 2021 --test -O tools/emulator_ui_test.rs --test-threads=1`: **PASS** (`155 passed; 0 failed`, `1.28 s`).
- Frozen Touch Baseline (`git diff --stat 29e34ad -- kernel/src/hal/platform/{geni_spi,ilitek_tddi,touch_controller_core}.rs`): **`0 B` diff**.
- Protected UFS / Userspace / USB (`git diff --stat -- kernel/src/hal/platform/ufs_hanoip.rs userspace/ kernel/src/drivers/usb_dwc3.rs`): **`0 B` diff** vs `M0-A`/`M0-B`.

---

## 4. Exact Physical Test Procedure Once `ZD2225QGHM` Is Connected

1. Reboot Moto G60 (`ZD2225QGHM`) into fastboot (`Power + Vol-Down` or `adb reboot bootloader`) and connect USB-C data cable to this Mac.
2. Verify serial & boot non-destructively into RAM **only**:
   ```bash
   fastboot devices -l
   fastboot boot target/indos-hanoip-boot.img
   ```
3. Execute on phone screen and report exact results/coordinates:
   - **Display Lab:** inspect all `4` corners (`TL/TR/BL/BR`), bottom border, orientation, `panel_w x panel_h`, `detected_hw_hz`, `backlight_mode`, `DSI0`, `WLED5` fields.
   - **TouchTest:** tap 4 corners, trace all 4 edges, top→bottom, left→right, full X diagonals, slow scroll in `Settings` and `Store`, 5x Quick Panel drag down/up, edge back gestures, rotation (if enabled).
   - **Brightness & CABC Tests A–D:** fix slider brightness (e.g., `50%` and `80%`), tap dark UI targets waiting `>= 5 s` per tap (check ~2 s drop), leave static `60 s`, toggle Dark ↔ Light UI.

# IND OS — BT-01: Interoperability & Verification Test Report

- **Date:** `2026-12-15`
- **Dedicated Suite:** [tools/bt01_obex_transfer_test.rs](file:///Users/dhan/IndOS/tools/bt01_obex_transfer_test.rs)
- **Physical Device (`ZD2225QGHM`) Interop:** **`UNVERIFIED`** (Moto G60 phone unavailable locally)

---

## 1. Host Verification Coverage Summary

| Category | Scenarios Verified (`bt01_obex_transfer_test.rs`) | Status |
|---|---|---|
| **Protocol Codecs & Framing** | SDP ServiceSearchAttrReq/Rsp OPP (`0x1105`) advertisement & discovery; unsupported profile rejection; RFCOMM `UIH`/`SABM` + 8-bit FCS tamper rejection (`InvalidFcs`); OBEX `CONNECT` & `PUT` UTF-16BE `Name`/`Type`/`Length`/`Body`/`End-of-Body` | **PASS** (Host simulation) |
| **WCN3990 `H4_ACL` Transport** | Multi-fragment TX (`520 B` L2CAP -> 3 ACL packets with `PB=0x02`/`0x01` + `IBS_WAKE_IND`) looped into connected RX reassembly + trailing `HCI_EVT_DISCONN_COMPLETE` | **PASS** (Mock UART) |
| **End-to-End File Transfers** | Small `.txt` object; duplicate filename collision (`hello.txt` -> `hello_1.txt`); PDF over FTP (`0x1106`) fallback when OPP disabled; `140 KiB` streaming image (`photo.qoi`) over ~300 OBEX chunks via IndFS with exact `CRC32C` match | **PASS** (In-memory `IndFs`) |
| **Security & Error Handling** | Path traversal rejection (`../../etc/passwd`), empty name rejection, reserved system file prefixing (`netcfg.db` -> `rx_netcfg.db`), unsafe executable blocking (`.apk`, `.exe`, `.sh`), insufficient IndFS storage (`OBEX 0xE0` + temp cleanup), peer decline (`0xC3`), user cancel (`ABORT`), link-loss disconnect, timeout (`8000 ms`) | **PASS** (Host simulation) |
| **Consumer UI & Accessibility** | Empty Main view, Nearby scan (`104 px` rows), Pair & Connect, File Picker, Transfer Progress + Cancel -> History, Incoming Consent banner Accept/Decline, Diagnostics view (`Verify HCI Codec`), zero overlap & `>= TOUCH_TARGET_MIN_H` across all views | **PASS** (`1080x2460` host framebuffer) |

---

## 2. Commands & Results Observed (Post Final Edit)

| Command | Result | Notes |
|---|---|---|
| `make check` | **PASS** (`0` warnings/errors) | `kernel` (QEMU), `kernel` (`hanoip_hw`), `userspace/devmgr`, `userspace/testsuite` |
| `make perf-check` | **PASS** (`3/3` + `userspace/ux`) | `SP-67` zero-heap & forbid-unsafe gate |
| `python3 ci/verify_dual_granule.py` | **PASS** | Dual-granule `16K/4K` & dual-target check |
| `rustc --edition 2021 -C opt-level=2 --test tools/bt01_obex_transfer_test.rs -o /tmp/bt01_obex_transfer_test && /tmp/bt01_obex_transfer_test --test-threads=1` | **PASS (`73/73`)** | All `BT-01` protocol, ACL, IndFS, security, UI + embedded WCN3990/UI suites |
| `rustc --edition 2021 -C opt-level=2 --test tools/emulator_ui_test.rs -o /tmp/emulator_ui_test_opt && /tmp/emulator_ui_test_opt --test-threads=1` | **PASS (`155/155`)** | Full UI & touch suite incl. Liquid Glass `60 Hz` budget (`0.09s`) |
| `rustc --edition 2021 --test tools/services_host_test.rs -o /tmp/services_host_test && /tmp/services_host_test --test-threads=1` | **PASS (`88/88`)** | All services incl. `telephony` (`M0-B`) |
| `rustc --edition 2021 --test tools/security_spine_ui_test.rs -o /tmp/security_spine_ui_test && /tmp/security_spine_ui_test` | **PASS (`61/61`)** | Consent/audit security spine |
| `tools/m1e_cpu_errata_host_test.rs` (`M1-E`), `m1d` (`9/9`), `m1c` (`6/6`), `m1a` (`8/8`), `m1b` (`6/6`), `m0d` (`13/13`) (`--test-threads=1`) | **PASS (`4/4`, `9/9`, `6/6`, `8/8`, `6/6`, `13/13`)** | Existing M0-D & M1-A..E suites preserved |
| `make kernel && ./tools/run_qemu.sh --kernel kernel/target/aarch64-unknown-none/debug/indk --timeout 5` | **PASS** | `[STAGE:155_EL0_MULTI_DAEMON_IPC_PASS] ... switches=29 preempts=10 yields=7` |
| `make kernel-hanoip` | **PASS** | `target/indos-hanoip-boot.img` (`3,149,824 bytes`, SHA-256 `5ea6187b44ce2c850c4f574db40e237c9d46bd9cf25ec7e5cc865bf873c7ab22`) |
| Physical Moto G60 (`ZD2225QGHM`) & Peer Phone OPP Test | **`UNVERIFIED`** | Device absent during session; live RF testing required |

---

## 3. Physical Phone Interoperability Verification Procedure (When `ZD2225QGHM` Is Connected)

1. Temporarily boot candidate image (non-destructive):
   `fastboot boot target/indos-hanoip-boot.img`
2. Open **Settings -> Bluetooth**; confirm WCN3990 initializes cleanly, turn on **Visible** (`HCI_OP_WRITE_SCAN_ENABLE 0x03`), and tap **Scan Nearby**.
3. Pair & connect to a nearby Android phone supporting Bluetooth OPP (`0x1105`).
4. **Outgoing Test:** Capture a screenshot or ensure a file exists in IndFS, tap **Send File**, select the file, verify real-time transfer progress bar reaches `100%` only after the receiving Android phone shows completion, and verify file integrity on the receiving phone.
5. **Incoming Test:** Push a small image and a PDF from the Android phone to Moto G60; verify Ind OS displays the **Incoming Bluetooth File** Accept/Decline banner without stalls, test both **Decline** (zero file saved) and **Accept** (file appears in IndFS & BT **Send File** picker, recent Transfers lists `Received`).
6. Open **Diagnostics** subview and confirm controller telemetry (`BD_ADDR`, SE3 UART stage, `OBEX/OPP` profile summary) and `Verify HCI Codec` are accessible without cluttering the consumer screen.

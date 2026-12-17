# IND OS — BT-01: Consumer Bluetooth UI & Transfer UX Design

- **Files Modified:**
  - [connectivity.rs](file:///Users/dhan/IndOS/kernel/src/ui/connectivity.rs)
  - [types.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell/types.rs)
  - [state.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell/state.rs)
  - [actions.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell/actions.rs)
  - [actions_guards.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell/actions_guards.rs)
  - [actions_connectivity.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell/actions_connectivity.rs)
  - [layout_settings.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell/layout_settings.rs)
  - [render_settings.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell/render_settings.rs)

---

## 1. Consumer-First Separation (`BtSettingsView`)

The Bluetooth settings experience (`SettingsCategory::Bluetooth`) is reorganized into four coherent full-screen views sharing zero-overlap `1080x2460` layout targets (`>= 80 px` minimum touch target, `104 px` row targets):

1. **`BtSettingsView::Main` (Primary Consumer View):**
   - **Hero Status Card:** Friendly state title (`Bluetooth` or connected peer name), concise status badge (`Off`, `Starting`, `Ready`, `Discovering`, `Connected`, `Disconnected`), human-readable visibility status (`Visible to nearby devices` / `Hidden to new scans`), paired count, and File Share status — with **raw MAC addresses, UART bases, HCI codec buttons, and controller stage labels removed from primary view**.
   - **Primary Action Grid:** `Bluetooth: On/Off`, `Scan Nearby`, `Visible: On/Off`, `Send File` (or `Transfer` when active), and `Diagnostics` button.
   - **Incoming File Consent Banner (`BtTransferUiPhase::IncomingOffer`):** Displays incoming filename, file-type badge (`IMG`/`PDF`/`DOC`/`VID`/`AUD`/`FILE`), formatted byte size, and explicit **`Accept`** / **`Decline`** controls.
   - **Paired Devices & Nearby Discovery Cards:** Readable device names, class/connection badges (`Phone`, `Audio`, `Keyboard`, `Connected`), `Connect`/`Disconnect`, `Forget`, and `104 px` nearby scan rows with empty-state guidance (`"No nearby devices found yet..."`).

2. **`BtSettingsView::FilePicker` (Send File Picker):**
   - Back navigation + `Transfers` shortcut.
   - Connected destination banner (warnings if no peer is connected yet).
   - Lists real user files from IndFS + Screenshots (filtering out internal `.db`, `~bt_rx.tmp`, and diagnostic logs) with file-type badge, filename, formatted byte size (`format_bytes_compact`), and `Send` action per `112 px` row.
   - Clean empty-state card when no shareable files exist yet.

3. **`BtSettingsView::Transfer` (Live Progress & History):**
   - Displays transfer direction (`Sending File` / `Receiving File`), filename, peer name, kind badge, smooth progress fill bar, formatted transferred/total bytes, and live phase message (`Connecting File Share...`, `Sending file...`, `Waiting for confirmation...`, `Receiving file...`, `File sent and confirmed`, `Transfer cancelled`, or exact error reason).
   - Provides `Cancel Transfer` while active, `Accept` / `Decline` for incoming offers, `Done` after terminal states, and a **Recent Transfers** history card (`Sent`, `Received`, `Declined`, `Cancelled`, `Failed`).

4. **`BtSettingsView::Diagnostics` (Advanced / Hardware Information):**
   - Houses all developer/hardware telemetry cleanly away from standard users: controller (`WCN3990 SE3 HSUART @ 0x88C000`), Local `BD_ADDR`, live driver state & bring-up stage, `OBEX/OPP` profile capabilities (`SDP 0x1105 | RFCOMM Ch 12 | MTU 1024`), scan request counter, paired raw MAC table, and the **`Verify HCI Codec`** self-test button.

---

## 2. Invariants Verified

- `#![forbid(unsafe_code)]` preserved across `kernel/src/ui/` and `kernel/src/services/`.
- `SP-67` zero-heap render fast-path budget passed (`make perf-check`).
- Non-overlapping target bounds (`!overlap(t, o)`) and accessible touch heights (`>= 80 px`, `104 px` scan rows) verified across all four Bluetooth views in `bt01_obex_transfer_test` and `emulator_ui_test`.

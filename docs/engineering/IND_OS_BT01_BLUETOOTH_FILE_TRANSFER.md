# IND OS — BT-01: Bluetooth File Transfer Protocol & Storage Architecture

- **Milestone:** `BT-01` (Workstream B: Bluetooth Object Push Profile File Transfer)
- **Date:** `2026-12-15`
- **Hardware Status:** **Implemented & Host-Verified (Protocol Loopback + WCN3990 H4_ACL + IndFS); Real-Phone Physical Silicon Interoperability `UNVERIFIED` (`ZD2225QGHM` unavailable)**

---

## 1. Audited Pre-Existing Bluetooth Baseline

Prior to `BT-01`, the Ind OS Bluetooth subsystem implemented controller bring-up (`WCN3990` over `QUPv3 SE3 HSUART @ 0x0088_C000`), H4/IBS sleep-wake (`0xFD/0xFC/0xFE`), EDL firmware/NVM TLV upload, BLE + Classic inquiry scanning, and single-link HCI connection (`HCI_OP_CREATE_CONN` / `HCI_OP_LE_CREATE_CONN` / `HCI_OP_DISCONNECT`), **but**:
- `Wcn3990BtController::poll_next_h4_event_nb` and `read_next_h4_event` silently discarded all incoming `H4_ACL` (`0x02`) packets (`acl_rx_discarded`).
- No outbound `H4_ACL` L2CAP transmit path existed.
- No L2CAP, SDP, RFCOMM, or OBEX protocol layers existed.
- `IndFS` supported whole-buffer `write_blob_extent` / `read_blob_into`, but lacked bounded-chunk streaming extent APIs and regular-file listing.

---

## 2. Implemented Protocol Stack ([bt_obex.rs](file:///Users/dhan/IndOS/kernel/src/drivers/bt_obex.rs))

Pure `no_std`, `#![forbid(unsafe_code)]`, zero-heap protocol implementation with bounded fixed buffers (`L2CAP_MAX_PDU = 1088`, `OBEX_MAX_LOCAL_PKT = 1024`, `OBEX_BODY_CHUNK_CAP = 480`):

1. **HCI ACL & L2CAP Transport Layer:**
   - Segmentation (`send_acl_l2cap` in [wcn3990_bt.rs](file:///Users/dhan/IndOS/kernel/src/drivers/wcn3990_bt.rs)) splits PDUs across `HCI_ACL_MAX_FRAG_BYTES = 251` with `PB=0x02` (First Flushable) and `PB=0x01` (Continuing) while asserting IBS TX wake.
   - Reassembly (`ingest_connected_acl_frag`) assembles complete L2CAP PDUs into a 4-slot connected-mode ring (`l2cap_rx_pdus`) whenever `BtHwStage::Connected`, preserving idle ACL discard semantics when disconnected.
   - L2CAP Signaling (`CID 0x0001`): `Connection Request/Response` (`PSM 0x0001` SDP, `PSM 0x0003` RFCOMM), `Configure Request/Response` (`L2CAP_DEFAULT_MTU = 672`), `Disconnection Request/Response`, and `Information Request/Response`.
2. **SDP Server & Client (`PSM 0x0001`):**
   - Advertises Ind OS **Object Push Profile (`UUID 0x1105`)** and **File Transfer Profile (`UUID 0x1106`)** records on `INDOS_OPP_RFCOMM_CHANNEL = 12` (`ServiceName = "IndOS OPP"` / `"IndOS FTP"`), including ProtocolDescriptorList (`L2CAP`, `RFCOMM`, `OBEX`) and SupportedFormatsList.
   - Initiator queries `UUID_OBEX_OPP (0x1105)` first, extracts the peer's RFCOMM channel (`1..=30`), and automatically falls back to `UUID_OBEX_FTP (0x1106)` before failing closed with `BtProtocolError::UnsupportedProfile`.
3. **RFCOMM Multiplexer & DLC (`PSM 0x0003`):**
   - Full ETSI TS 07.10 framing (`SABM`, `UA`, `DM`, `DISC`, `UIH`), single/two-byte EA length encoding, Parameter Negotiation (`MCC PN`), Modem Status (`MCC MSC`), and 8-bit FCS (`rfcomm_fcs`, rejecting corrupted frames with `BtProtocolError::InvalidFcs`).
4. **OBEX Session & Streaming Object Push (`BtOppSession`):**
   - `CONNECT (0x80)` packet-size negotiation, multi-chunk streaming `PUT (0x02)` / `PUT Final (0x82)` encoding `Name (0x01)` UTF-16BE, `Type (0x42)` MIME, `Length (0xC3)`, `Body (0x48)`, and `End-of-Body (0x49)`.
   - Handles `0x90 Continue`, `0xA0 OK`, `0xC3 Forbidden` (Declined), `0xCF Unsupported Media`, `0xE0 Insufficient Storage`, `ABORT (0xFF)`, and `DISCONNECT (0x81)`.
   - Never marks outgoing transfer completed until peer explicitly confirms with `0xA0 OK` on `PUT Final`.
   - Enforces `BT_OP_STEP_TIMEOUT_MS = 8000` and clean link-loss handling (`on_link_disconnected`).

---

## 3. Streaming Storage & Transfer Security ([bt_transfer.rs](file:///Users/dhan/IndOS/kernel/src/services/bt_transfer.rs), [indfs.rs](file:///Users/dhan/IndOS/kernel/src/fs/indfs.rs), [persist.rs](file:///Users/dhan/IndOS/kernel/src/fs/persist.rs))

- **Zero Full-File RAM Buffering:**
  - Outgoing TX reads chunks (`<= 480 B`) on demand via `read_blob_chunk_at` / `read_named_blob_chunk_at`.
  - Incoming RX reserves a contiguous temporary extent (`BT_TEMP_RX_FILENAME = "~bt_rx.tmp"`) with `begin_streaming_blob`, streams chunks via `write_blob_chunk_at` (using only a stack `[u8; 4096]` block buffer with per-block CRC32C), and atomically commits to the resolved filename via WAL-journaled `finalize_streaming_blob`.
  - Any decline, cancel, timeout, storage failure, or mid-transfer peer disconnect immediately deletes `~bt_rx.tmp` cleanly.
- **Security Controls:**
  - `sanitize_bt_filename`: rejects empty strings, NUL bytes, and `..` path traversal; extracts basename only; replaces unsafe characters with `_`; prevents overwriting reserved system files (`netcfg.db`, `settings.db`, `alarms.db`, etc.) by prefixing `rx_`; preserves extension within IndFS's 24-byte limit.
  - `classify_file_kind`: classifies `Image`, `Video`, `Pdf`, `Document`, `Audio`, `Binary`, and rejects executable/script payloads (`.exe`, `.sh`, `.bat`, `.elf`, `.so`, `.apk`, `.js`, `.cmd`).
  - `resolve_unique_bt_filename`: disambiguates collisions cleanly (`stem_1.ext`..`stem_99.ext`).
  - `check_incoming_quota`: enforces `BT_MAX_TRANSFER_BYTES = 4 MiB` and preserves `BT_RX_QUOTA_RESERVE_BLOCKS = 4` free IndFS blocks.
  - **User Consent & Zero Auto-Execution:** Incoming offers enter `RxAwaitingConsent` (`BtAcceptIncomingTransfer` / `BtDeclineIncomingTransfer`); `auto_execute_allowed` is always `false`.

---

## 4. Hanoip Non-Blocking Integration ([wifi_bt_api.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_wireless/wifi_bt_api.rs), [hanoip_probes.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_probes.rs), [event_loop.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display/event_loop.rs))

- `UiAction::BtToggleDiscoverable` now syncs real HCI scan enable (`HCI_OP_WRITE_SCAN_ENABLE 0x0C1A`: `0x03` vs `0x02`) via `hanoip_bt_set_discoverable`.
- `hanoip_bt_opp_poll_step` executes non-blocking ACL TX/RX pumping and storage callbacks outside `HANOIP_WIRELESS.lock()` (preserving flat, non-nested M1-C lock order) whenever `!touch_busy` on `bt_due` ticks.

---

## 5. Remaining Limitations

- **Physical Silicon & Peer Phone Interop (`UNVERIFIED`):** Moto G60 (`ZD2225QGHM`) is unavailable locally, so real-air RFCOMM/OBEX interoperability with Android/iOS phones and live SE3 HSUART ACL flow control remain `UNVERIFIED`.
- **Single Active Transfer Session:** Current bounded zero-heap engine supports one active OPP/FTP transfer session at a time (sequential transfers supported with history log).
- **24-Byte IndFS Filename Cap:** Long filenames are truncated cleanly at stem boundary while preserving extension to match `IndFs::Inode.name` (`[u8; 24]`).

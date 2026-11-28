# Gate G7 Live Audit & Network / Update Revalidation Report (`SP-51..SP-59`)

**Document ID:** `INDOS-G7-LIVE-REVAL-2026-11-29`  
**Phase:** Phase 7 — Network + Updates + Service Completion (`SP-51..SP-59`)  
**Policy Note:** Purged Oct-27 `efe308b` Stage 248 logs remain invalidated and permanently unrestored (`DEBT-10`). Gate G7 validation relies on real executable tests in `userspace/net` (`indus-net`) and `userspace/store` (`AbUpdateEngine`), cross-target `aarch64-unknown-none` verification, CycloneDX 1.5 SBOM verification, and live QEMU VirtIO-MMIO net device discovery (`evidence/G4/qemu_virtio_attach.log`).

## 1. Executed Test & Verification Coverage (`SP-51..SP-59`)

1. **Core Network Stack (`SP-51`, `userspace/net/src/{types,ethernet,ipv4,udp,tcp,socket}.rs`):**
   - `test_sp51_socket_capability_and_headers` verifies `CAP_NET_SOCKET` capability token gating (`PermissionDenied` without cap), port collision isolation (`PortInUse`), Ethernet/IPv4/UDP/TCP header roundtrip serialization with RFC 1071 IPv4 checksums, and `TcpStateMachine` transitions (`Closed -> SynSent -> Established -> Closed`).
2. **TLS 1.3 Framing & Trust Anchor Pinning (`SP-52`, `userspace/net/src/tls.rs`, `ADR-004`):**
   - `test_sp52_tls_framing_and_cert_pinning` verifies TLS 1.3 record headers (`TlsHandshakeEngine::build_client_hello`, `TlsStream::send_encrypted` after handshake completion) and FNV-1a fingerprint/hostname rejection in `TlsCertificateValidator`.
3. **Firewall, DHCP, & Anti-Spoof DNS (`SP-53`, `userspace/net/src/{firewall,dhcp,dns}.rs`):**
   - `test_sp53_firewall_dhcp_and_dns` verifies `FirewallEngine` `INV-FW-001` default-deny inbound posture, `CAP_NET_FIREWALL_ADMIN`-gated rule installation, DHCP Discover/Offer/Ack XID state-machine transitions, and DNS TxID spoofing rejection (`PermissionDenied`).
4. **A/B Update Rollback & Resilience Soak (`SP-54`, `SP-58`, `userspace/net/src/{update,soak}.rs`, `userspace/store/src/ab_update.rs`):**
   - `test_sp54_sp58_ota_update_rollback_and_storm` and `indus-store::tests::test_inv_str_001_002_tamper_and_ab_update_rollback` verify consent policy gating (`PolicyDenied`), invalid signature (`InvalidSignature`) and payload tamper (`TamperedImage`) rejection, atomic `SlotA -> SlotB` activation, automatic rollback on `verify_health(false)`, simulated mid-update power cut survival, and 100-packet malformed packet storm handling (`fuzzing_panics = 0`, `packets_dropped = 100`).
5. **2-of-3 Threshold Signing & Revocation (`SP-55`, `userspace/net/src/ceremony.rs`):**
   - `test_sp55_key_ceremony_quorum_and_revocation` verifies 2-of-3 quorum enforcement, duplicate/invalid signature rejection, and custodian revocation blocking.
6. **Outbound Leak Sentinel & Network Interop (`SP-56`, `SP-57`, `userspace/net/src/{sentinel,interop}.rs`):**
   - `test_sp56_sp57_leak_sentinel_and_interop` verifies unconsented egress interception (`SentinelAction::HoldForConsent`, `routed_to_trusted_ui = true`, IP quarantine), 3x burst alert tagging (`AlertOnly`), capability-gated file transfer frames (`REQUIRED_FILE_READ_CAP`), authenticated remote shell commands, and `LoopbackBus::ping_pong`.
7. **Live QEMU `virtio-net` MMIO Discovery & `Rule N-01` / `Rule N-04`:**
   - Live QEMU MMIO probe (`evidence/G4/qemu_virtio_attach.log`) confirms VirtIO-MMIO net device attachment (`net=1`, `vendor=0x554D4551`).
   - `cargo check -p indus-net --target aarch64-unknown-none` passes with `0 unsafe` blocks across `userspace/net/src/`.

## 2. Explicit External & Hardware Non-Claims

- **TLS Cryptography Scope (`DEC-004`):** `userspace/net/src/tls.rs` implements TLS 1.3 record/handshake framing and structural pinning (FNV-1a checksum stub); full external `rustls` AEAD cipher execution is not linked in the offline in-tree build.
- **Physical Radio & Flash Hardware:** Zero `WCN3990` Wi-Fi/BT hardware drivers exist (`SP-86`), and physical UFS NAND slot writes remain blocked by `INV-UFS-JRN-003` (`Rule N-06`).

#![no_std]

//! Ind OS Network Stack Core Library (SP-51, REQ-KRN-110)
//!
//! Architectural Invariants:
//! - INV-NET-001: Sockets as capability tokens (Zero ambient network authority)
//! - INV-NET-002: Bounded packet parsing and zero heap allocation in fast path
//! - INV-NET-003: Non-bypassable kernel socket table and port namespace isolation

pub mod types;
pub mod ethernet;
pub mod ipv4;
pub mod udp;
pub mod tcp;
pub mod socket;
pub mod tls;
pub mod dns;
pub mod dhcp;
pub mod firewall;

pub use types::{
    EtherType, Ipv4Address, IpProtocol, MacAddress, NetError, SocketType, TcpState,
    CAP_NET_BIND, CAP_NET_CONNECT, CAP_NET_LISTEN, CAP_NET_RAW, CAP_NET_RECV, CAP_NET_SEND,
    CAP_NET_SOCKET, DEFAULT_MTU, MAX_SOCKETS, SOCKET_BUF_SIZE,
};

pub use ethernet::{EthernetHeader, ETHERNET_HEADER_LEN};
pub use ipv4::{Ipv4Header, IPV4_MIN_HEADER_LEN};
pub use udp::{UdpHeader, UDP_HEADER_LEN};
pub use tcp::{
    TcpHeader, TcpStateMachine, TCP_FLAG_ACK, TCP_FLAG_FIN, TCP_FLAG_PSH, TCP_FLAG_RST,
    TCP_FLAG_SYN, TCP_FLAG_URG, TCP_MIN_HEADER_LEN,
};
pub use socket::{Socket, SocketCapToken, SocketTable};
pub use tls::{
    CipherSuite, TlsCertificateValidator, TlsHandshakeEngine, TlsRecordHeader, TlsRecordType,
    TlsSessionState, TlsStream, TLS_RECORD_HEADER_LEN, TLS_VERSION_1_3,
};
pub use dns::{DnsHeader, DnsResolver, DNS_HEADER_LEN, DNS_PORT};
pub use dhcp::{
    DhcpClient, DhcpLease, DhcpMessageType, DhcpState, DHCP_CLIENT_PORT, DHCP_MAGIC_COOKIE,
    DHCP_SERVER_PORT,
};
pub use firewall::{
    FilterAction, FirewallEngine, FirewallRule, PacketDirection, CAP_NET_FIREWALL_ADMIN,
    MAX_FIREWALL_RULES,
};
pub mod update;
pub use update::{
    SlotId, SlotState, UpdateError, UpdateManager, UpdateManifest, UpdatePolicy,
    AUTHORIZED_UPDATE_SIGNATURE,
};
pub mod ceremony;
pub use ceremony::{
    CeremonyError, CustodianKey, CustodianStatus, ThresholdSigningEngine,
    MAX_CUSTODIANS, REQUIRED_THRESHOLD,
};
pub mod sentinel;
pub use sentinel::{
    FlowClass, LeakAlert, LeakAnomalyType, NetworkFlowDescriptor, NetworkLeakSentinel,
    SentinelAction, LEAK_BURST_THRESHOLD_FACTOR, MAX_LEAK_ALERTS, MAX_QUARANTINED_IPS,
};
pub mod interop;
pub use interop::{
    FileTransferFrame, FileTransferOp, InteropError, LoopbackBus, NetRemoteShellSession,
    NetworkFileTransferEngine, NETSHELL_AUTH_SECRET, NFTP_PAYLOAD_SIZE, REQUIRED_FILE_READ_CAP,
    REQUIRED_FILE_WRITE_CAP,
};
pub mod soak;
pub use soak::{
    NetFuzzScenario, NetSoakHarness, NetSoakReport, DEFAULT_STORM_PACKET_COUNT,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv1a_32(bytes: &[u8]) -> u32 {
        let mut hash: u32 = 0x811c9dc5;
        for &b in bytes {
            hash ^= b as u32;
            hash = hash.wrapping_mul(0x01000193);
        }
        hash
    }

    #[test]
    fn test_sp51_socket_capability_and_headers() {
        let mut table = SocketTable::new();
        assert_eq!(
            table.create_socket(SocketType::Stream, 0).err(),
            Some(NetError::PermissionDenied)
        );

        let cap = CAP_NET_SOCKET | CAP_NET_BIND | CAP_NET_LISTEN | CAP_NET_CONNECT | CAP_NET_SEND | CAP_NET_RECV;
        let sock1 = table.create_socket(SocketType::Stream, cap).unwrap();
        let sock2 = table.create_socket(SocketType::Stream, cap).unwrap();

        table.bind(&sock1, Ipv4Address::loopback(), 8080).unwrap();
        assert_eq!(
            table.bind(&sock2, Ipv4Address::loopback(), 8080),
            Err(NetError::PortInUse)
        );

        let eth = EthernetHeader {
            dst_mac: MacAddress::broadcast(),
            src_mac: MacAddress::new([0x02, 0x00, 0x00, 0x00, 0x00, 0x01]),
            ether_type: EtherType::Ipv4,
        };
        let mut frame = [0u8; 64];
        let eth_len = eth.serialize(&mut frame).unwrap();
        assert_eq!(eth_len, ETHERNET_HEADER_LEN);
        let (parsed_eth, _) = EthernetHeader::parse(&frame).unwrap();
        assert_eq!(parsed_eth.ether_type, EtherType::Ipv4);

        let mut ip = Ipv4Header {
            ihl: 5,
            tos: 0,
            total_length: 40,
            identification: 42,
            flags_and_offset: 0,
            ttl: 64,
            protocol: IpProtocol::Tcp,
            checksum: 0,
            src_ip: Ipv4Address::new(10, 0, 2, 15),
            dst_ip: Ipv4Address::new(10, 0, 2, 2),
        };
        let ip_len = ip.serialize(&mut frame[eth_len..]).unwrap();
        assert_eq!(ip_len, IPV4_MIN_HEADER_LEN);
        let (parsed_ip, _) = Ipv4Header::parse(&frame[eth_len..]).unwrap();
        assert_eq!(parsed_ip.protocol, IpProtocol::Tcp);

        let tcp = TcpHeader {
            src_port: 50000,
            dst_port: 443,
            seq_num: 1,
            ack_num: 0,
            data_offset: 5,
            flags: TCP_FLAG_SYN,
            window_size: 4096,
            checksum: 0x1234,
            urgent_ptr: 0,
        };
        let mut tcp_buf = [0u8; TCP_MIN_HEADER_LEN];
        assert_eq!(tcp.serialize(&mut tcp_buf).unwrap(), TCP_MIN_HEADER_LEN);
        let (parsed_tcp, _) = TcpHeader::parse(&tcp_buf).unwrap();
        assert!(parsed_tcp.is_syn());

        let s1 = TcpStateMachine::step(TcpState::Closed, TCP_FLAG_SYN, true).unwrap();
        assert_eq!(s1, TcpState::SynSent);
        let s2 = TcpStateMachine::step(s1, TCP_FLAG_SYN | TCP_FLAG_ACK, true).unwrap();
        assert_eq!(s2, TcpState::Established);
        assert_eq!(TcpStateMachine::step(s2, TCP_FLAG_RST, true).unwrap(), TcpState::Closed);

        let udp = UdpHeader {
            src_port: 5353,
            dst_port: 53,
            length: 16,
            checksum: 0,
        };
        let mut udp_buf = [0u8; UDP_HEADER_LEN];
        assert_eq!(udp.serialize(&mut udp_buf).unwrap(), UDP_HEADER_LEN);
        assert_eq!(UdpHeader::parse(&udp_buf).unwrap().0.dst_port, 53);
    }

    #[test]
    fn test_sp52_tls_framing_and_cert_pinning() {
        let mut hello_buf = [0u8; 256];
        let hello_len = TlsHandshakeEngine::build_client_hello("updates.indos.local", &mut hello_buf).unwrap();
        assert!(hello_len > TLS_RECORD_HEADER_LEN);
        let (rec_hdr, _) = TlsRecordHeader::parse(&hello_buf[..hello_len]).unwrap();
        assert_eq!(rec_hdr.record_type, TlsRecordType::Handshake);

        let cert = b"CN=updates.indos.local;O=IndOS;TLS13";
        let fp = fnv1a_32(cert);
        assert_eq!(
            TlsCertificateValidator::verify_certificate(cert, fp, "updates.indos.local"),
            Ok(true)
        );
        assert_eq!(
            TlsCertificateValidator::verify_certificate(cert, fp ^ 1, "updates.indos.local"),
            Err(NetError::InvalidChecksum)
        );
        assert_eq!(
            TlsCertificateValidator::verify_certificate(cert, fp, "evil.example"),
            Err(NetError::PermissionDenied)
        );

        let mut table = SocketTable::new();
        let ro_sock = table.create_socket(SocketType::Stream, CAP_NET_SOCKET).unwrap();
        assert_eq!(TlsStream::new(ro_sock, "updates.indos.local").err(), Some(NetError::PermissionDenied));

        let rw_sock = table
            .create_socket(SocketType::Stream, CAP_NET_SOCKET | CAP_NET_CONNECT | CAP_NET_SEND)
            .unwrap();
        let mut stream = TlsStream::new(rw_sock, "updates.indos.local").unwrap();
        let mut enc_out = [0u8; 64];
        assert_eq!(stream.send_encrypted(b"ping", &mut enc_out), Err(NetError::StateMismatch));

        stream.complete_handshake(CipherSuite::Aes128GcmSha256);
        let written = stream.send_encrypted(b"ping", &mut enc_out).unwrap();
        assert_eq!(written, TLS_RECORD_HEADER_LEN + 4);
        assert_eq!(TlsRecordHeader::parse(&enc_out[..written]).unwrap().0.record_type, TlsRecordType::ApplicationData);
    }

    #[test]
    fn test_sp53_firewall_dhcp_and_dns() {
        let mut fw = FirewallEngine::new();
        let remote = Ipv4Address::new(192, 0, 2, 10);
        // INV-FW-001: Default-deny inbound
        assert_eq!(
            fw.filter_packet(PacketDirection::Inbound, IpProtocol::Tcp, remote, 443),
            FilterAction::Deny
        );
        assert_eq!(
            fw.filter_packet(PacketDirection::Outbound, IpProtocol::Tcp, remote, 443),
            FilterAction::Allow
        );

        assert_eq!(
            fw.add_rule(0, PacketDirection::Inbound, IpProtocol::Tcp, None, 443, 443, FilterAction::Allow),
            Err(NetError::PermissionDenied)
        );
        fw.add_rule(
            CAP_NET_FIREWALL_ADMIN,
            PacketDirection::Inbound,
            IpProtocol::Tcp,
            None,
            443,
            443,
            FilterAction::Allow,
        )
        .unwrap();
        assert_eq!(
            fw.filter_packet(PacketDirection::Inbound, IpProtocol::Tcp, remote, 443),
            FilterAction::Allow
        );
        assert_eq!(
            fw.filter_packet(PacketDirection::Inbound, IpProtocol::Tcp, remote, 22),
            FilterAction::Deny
        );

        let mut dhcp = DhcpClient::new(MacAddress::new([0x52, 0x54, 0x00, 0x12, 0x34, 0x56]), 0xDEAD_BEEF);
        let mut dhcp_buf = [0u8; 300];
        assert!(dhcp.build_discover(&mut dhcp_buf).unwrap() >= 240);
        assert_eq!(dhcp.state, DhcpState::Selecting);
        assert_eq!(
            dhcp.handle_offer(Ipv4Address::new(10, 0, 2, 15), 0x1111_2222),
            Err(NetError::StateMismatch)
        );
        dhcp.handle_offer(Ipv4Address::new(10, 0, 2, 15), 0xDEAD_BEEF).unwrap();
        let lease = dhcp
            .handle_ack(0xDEAD_BEEF, Ipv4Address::new(10, 0, 2, 2), Ipv4Address::new(10, 0, 2, 3), 3600)
            .unwrap();
        assert_eq!(dhcp.state, DhcpState::Bound);
        assert_eq!(lease.assigned_ip, Ipv4Address::new(10, 0, 2, 15));

        let mut dns_q = [0u8; 64];
        let qlen = DnsResolver::build_query(0x4242, "updates.indos.local", &mut dns_q).unwrap();
        assert!(qlen > DNS_HEADER_LEN);
        let resp = [
            0x42, 0x42, // id
            0x81, 0x80, // flags: standard query response
            0x00, 0x01, // qdcount
            0x00, 0x01, // ancount
            0x00, 0x00, // nscount
            0x00, 0x00, // arcount
            10, 0, 2, 99, // A record payload tail
        ];
        assert_eq!(
            DnsResolver::parse_response(0x9999, &resp),
            Err(NetError::PermissionDenied)
        );
        assert_eq!(
            DnsResolver::parse_response(0x4242, &resp).unwrap(),
            Ipv4Address::new(10, 0, 2, 99)
        );
    }

    #[test]
    fn test_sp54_sp58_ota_update_rollback_and_storm() {
        let payload = [0xA5u8; 512];
        let valid_hash = UpdateManager::compute_checksum(&payload);
        let manifest = UpdateManifest {
            version_code: 200,
            target_slot: SlotId::SlotB,
            image_hash: valid_hash,
            signature: AUTHORIZED_UPDATE_SIGNATURE,
            size_bytes: payload.len(),
        };

        let mut mgr = UpdateManager::new(SlotId::SlotA);
        assert_eq!(mgr.verify_and_stage(&manifest, &payload, false), Err(UpdateError::PolicyDenied));

        let bad_sig = UpdateManifest { signature: 0xDEAD_0000, ..manifest };
        assert_eq!(mgr.verify_and_stage(&bad_sig, &payload, true), Err(UpdateError::InvalidSignature));

        let mut tampered = payload;
        tampered[0] ^= 0xFF;
        assert_eq!(mgr.verify_and_stage(&manifest, &tampered, true), Err(UpdateError::TamperedImage));

        mgr.verify_and_stage(&manifest, &payload, true).unwrap();
        assert_eq!(mgr.atomic_switch().unwrap(), SlotId::SlotB);
        assert_eq!(mgr.verify_health(false), Err(UpdateError::VerificationFailed));
        assert_eq!(mgr.active_slot, SlotId::SlotA);
        assert_eq!(mgr.slot_states[SlotId::SlotB as usize], SlotState::RolledBack);

        assert!(NetSoakHarness::simulate_power_cut_mid_update());
        let storm = NetSoakHarness::run_packet_storm(DEFAULT_STORM_PACKET_COUNT);
        assert!(storm.passed);
        assert_eq!(storm.fuzzing_panics, 0);
        assert_eq!(storm.packets_fuzzed, DEFAULT_STORM_PACKET_COUNT);
        assert_eq!(storm.packets_dropped, DEFAULT_STORM_PACKET_COUNT);
        assert!(storm.interrupted_update_recovered);
    }

    #[test]
    fn test_sp55_key_ceremony_quorum_and_revocation() {
        let mut ceremony = ThresholdSigningEngine::new();
        ceremony.register_custodian(1, "Founder", 0x1000).unwrap();
        ceremony.register_custodian(2, "SecLead", 0x2000).unwrap();
        ceremony.register_custodian(3, "InfraLead", 0x3000).unwrap();

        assert_eq!(ceremony.submit_signature(1, 0x0000), Err(CeremonyError::InvalidSignature));
        ceremony.submit_signature(1, 0x1000 ^ 0x516E).unwrap();
        assert!(!ceremony.is_quorum_satisfied());
        assert_eq!(
            ceremony.submit_signature(1, 0x1000 ^ 0x516E),
            Err(CeremonyError::DuplicateSignature)
        );
        ceremony.submit_signature(2, 0x2000 ^ 0x516E).unwrap();
        assert!(ceremony.is_quorum_satisfied());

        ceremony.revoke_custodian(3).unwrap();
        assert_eq!(
            ceremony.submit_signature(3, 0x3000 ^ 0x516E),
            Err(CeremonyError::CustodianRevoked)
        );
    }

    #[test]
    fn test_sp56_sp57_leak_sentinel_and_interop() {
        let mut sentinel = NetworkLeakSentinel::new(1024);
        let unconsented = NetworkFlowDescriptor {
            src_port: 40000,
            dst_ip: [198, 51, 100, 7],
            dst_port: 443,
            protocol: 6,
            bytes_sent: 256,
            has_consent_token: false,
            is_system_critical: false,
        };
        assert_eq!(sentinel.inspect_outbound_flow(&unconsented), SentinelAction::HoldForConsent);
        assert!(sentinel.is_quarantined([198, 51, 100, 7]));
        assert_eq!(sentinel.alert_count(), 1);
        assert!(sentinel.alerts()[0].unwrap().routed_to_trusted_ui);
        assert_eq!(sentinel.inspect_outbound_flow(&unconsented), SentinelAction::Quarantine);

        let burst = NetworkFlowDescriptor {
            src_port: 40001,
            dst_ip: [192, 0, 2, 50],
            dst_port: 443,
            protocol: 6,
            bytes_sent: 1024 * LEAK_BURST_THRESHOLD_FACTOR,
            has_consent_token: true,
            is_system_critical: false,
        };
        assert_eq!(sentinel.inspect_outbound_flow(&burst), SentinelAction::AlertOnly);

        let nftp = NetworkFileTransferEngine::new();
        let bad_read = FileTransferFrame {
            op: FileTransferOp::Read,
            cap_token: 0,
            path_hash: 0xAA,
            offset: 0,
            length: 4,
            payload: [0; NFTP_PAYLOAD_SIZE],
        };
        assert_eq!(nftp.process_frame(&bad_read), Err(InteropError::AccessDenied));
        let good_read = FileTransferFrame { cap_token: REQUIRED_FILE_READ_CAP, ..bad_read };
        assert_eq!(nftp.process_frame(&good_read).unwrap().op, FileTransferOp::Ack);

        let mut shell = NetRemoteShellSession::new(7);
        assert_eq!(shell.execute("status"), Err(InteropError::UnauthenticatedSession));
        assert_eq!(shell.authenticate(0xBAD), Err(InteropError::InvalidAuthToken));
        shell.authenticate(NETSHELL_AUTH_SECRET).unwrap();
        let out = shell.execute("status").unwrap();
        assert_eq!(&out[..14], b"INDOS_OK_NETSH");
        assert_eq!(LoopbackBus::ping_pong(0x1234_5678) ^ 0xA5A5_5A5A, 0x1234_5678);
    }
}








//! Shared Native Network & Wireless Connectivity Service (`B` / `Part 2 Item 10`)
//!
//! Unifies WCN3990 SNOC Wi-Fi (`wifi_net` WPA2-PSK/DHCPv4/ARP/DNS), Cherokee BT HCI/H4,
//! and honest hardware transport readiness for Ind Store, Settings, Location A-GPS, and Status Bar.

#![forbid(unsafe_code)]

use crate::sync::Spinlock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkReachability {
    Unavailable = 0,
    Initializing = 1,
    AssociatedNoIp = 2,
    Ipv4DhcpBound = 3,
}

impl NetworkReachability {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "No Wireless Data Path",
            Self::Initializing => "Initializing",
            Self::AssociatedNoIp => "Associated (Awaiting DHCPv4)",
            Self::Ipv4DhcpBound => "Connected (IPv4 Ready)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectivitySummary {
    pub wifi_hw_ready: bool,
    pub wifi_initializing: bool,
    pub wifi_associated: bool,
    pub wifi_dhcp_bound: bool,
    pub wifi_ipv4: [u8; 4],
    pub bt_hw_ready: bool,
    pub bt_initializing: bool,
    pub bt_connected: bool,
    pub reachability: NetworkReachability,
    pub wifi_detail: &'static str,
    pub bt_detail: &'static str,
}

impl ConnectivitySummary {
    pub const fn unavailable() -> Self {
        Self {
            wifi_hw_ready: false,
            wifi_initializing: false,
            wifi_associated: false,
            wifi_dhcp_bound: false,
            wifi_ipv4: [0; 4],
            bt_hw_ready: false,
            bt_initializing: false,
            bt_connected: false,
            reachability: NetworkReachability::Unavailable,
            wifi_detail: "Wi-Fi unavailable",
            bt_detail: "Bluetooth unavailable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetServiceError {
    WifiNotConnected,
    DhcpNotBound,
    DnsUnavailable,
}

impl NetServiceError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::WifiNotConnected => "ENOTCONN: Connect to Wi-Fi network first",
            Self::DhcpNotBound => "EAGAIN: Waiting for DHCPv4 IP assignment",
            Self::DnsUnavailable => "EHOSTUNREACH: Offline — external DNS/HTTP unavailable",
        }
    }
}

static NET_SVC: Spinlock<ConnectivitySummary> = Spinlock::new(ConnectivitySummary::unavailable());

pub fn update_from_wireless_state(
    wifi_hw_ready: bool,
    wifi_initializing: bool,
    wifi_associated: bool,
    wifi_dhcp_bound: bool,
    wifi_ipv4: [u8; 4],
    wifi_detail: &'static str,
    bt_hw_ready: bool,
    bt_initializing: bool,
    bt_connected: bool,
    bt_detail: &'static str,
) -> ConnectivitySummary {
    let reachability = if wifi_dhcp_bound && wifi_ipv4 != [0, 0, 0, 0] {
        NetworkReachability::Ipv4DhcpBound
    } else if wifi_associated {
        NetworkReachability::AssociatedNoIp
    } else if wifi_initializing {
        NetworkReachability::Initializing
    } else {
        NetworkReachability::Unavailable
    };

    let s = ConnectivitySummary {
        wifi_hw_ready,
        wifi_initializing,
        wifi_associated,
        wifi_dhcp_bound,
        wifi_ipv4,
        bt_hw_ready,
        bt_initializing,
        bt_connected,
        reachability,
        wifi_detail,
        bt_detail,
    };
    *NET_SVC.lock() = s;
    s
}

#[cfg(not(test))]
pub fn refresh_from_hardware() -> ConnectivitySummary {
    let ws = crate::hal::platform::hanoip_wireless::wireless_snapshot();
    let wifi_assoc = matches!(
        ws.wifi_stage,
        crate::drivers::wcn3990_wifi::WifiHwStage::Connected
    );
    let bt_conn = matches!(
        ws.bt_stage,
        crate::drivers::wcn3990_bt::BtHwStage::Connected
    );
    update_from_wireless_state(
        ws.wifi_ready,
        ws.wifi_initializing,
        wifi_assoc,
        ws.wifi_dhcp_bound,
        ws.wifi_ipv4,
        ws.wifi_detail_label,
        ws.bt_ready,
        ws.bt_initializing,
        bt_conn,
        ws.bt_detail_label,
    )
}

pub fn snapshot() -> ConnectivitySummary {
    *NET_SVC.lock()
}

pub fn check_external_transport_ready() -> Result<[u8; 4], NetServiceError> {
    let s = *NET_SVC.lock();
    if !s.wifi_associated {
        return Err(NetServiceError::WifiNotConnected);
    }
    if !s.wifi_dhcp_bound || s.wifi_ipv4 == [0, 0, 0, 0] {
        return Err(NetServiceError::DhcpNotBound);
    }
    Ok(s.wifi_ipv4)
}

pub fn format_ipv4(ip: [u8; 4], out: &mut [u8; 16]) -> &str {
    let mut pos = 0usize;
    for (i, &b) in ip.iter().enumerate() {
        let mut n = b;
        let mut digs = [0u8; 3];
        let mut d = 0usize;
        if n == 0 {
            digs[0] = b'0';
            d = 1;
        } else {
            while n > 0 {
                digs[d] = b'0' + (n % 10);
                n /= 10;
                d += 1;
            }
        }
        while d > 0 {
            d -= 1;
            if pos < out.len() {
                out[pos] = digs[d];
                pos += 1;
            }
        }
        if i < 3 && pos < out.len() {
            out[pos] = b'.';
            pos += 1;
        }
    }
    core::str::from_utf8(&out[..pos]).unwrap_or("0.0.0.0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connectivity_service_requires_dhcp_bound_before_transport_ready() {
        let _ = update_from_wireless_state(
            true, false, true, false, [0; 4], "Associated", false, false, false, "Off",
        );
        assert_eq!(check_external_transport_ready(), Err(NetServiceError::DhcpNotBound));

        let sum = update_from_wireless_state(
            true,
            false,
            true,
            true,
            [192, 168, 1, 42],
            "Bound",
            true,
            false,
            true,
            "ACL Connected",
        );
        assert_eq!(sum.reachability, NetworkReachability::Ipv4DhcpBound);
        assert_eq!(check_external_transport_ready(), Ok([192, 168, 1, 42]));
        let mut buf = [0u8; 16];
        assert_eq!(format_ipv4([192, 168, 1, 42], &mut buf), "192.168.1.42");
    }
}

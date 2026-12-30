//! The network, on macOS: the routing table, and the hardware ports.
//!
//! # Never compiled for a Mac, never run
//!
//! Written on a Windows machine from the documented output of `route`
//! and `networksetup`. Never run on a Mac; both parsers are tested on
//! every machine against sample output written from that documentation,
//! not from output this machine has seen.
//!
//! # Why not `SCNetworkReachability`
//!
//! It is the right API, and it answers with the authority Windows'
//! Network List Manager has. It is also `CFRunLoop`-shaped (a callback
//! and a scheduled source) for anything beyond a flags read, and the
//! synchronous read is the one Apple documents as not to use. Reading
//! the routing table is a smaller, honest answer, and its limit is
//! said here: it does not say whether the Internet *answers*. A
//! captive portal has a default route too.

use std::process::{Command, Stdio};

use crate::error::OsError;
use crate::net::{Interface, Link, Network, Reach, WiFi, link_from_name, quality_of};

fn said(program: &str, arguments: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

/// The interface of the default route, from `route -n get default`,
/// whose output is a block of `key: value` lines including
/// `interface: en0`.
pub(crate) fn default_interface(route: &str) -> Option<&str> {
    route.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key.trim() != "interface" {
            return None;
        }
        let name = value.trim();
        (!name.is_empty()).then_some(name)
    })
}

/// What `networksetup -listallhardwareports` says this device is: the
/// output pairs a `Hardware Port:` line with the `Device:` line under
/// it.
///
/// Needed because `en0` is Wi-Fi on a laptop and Ethernet on a desktop:
/// the name alone cannot tell, and this table can.
pub(crate) fn port_of(ports: &str, device: &str) -> Option<Link> {
    let mut port: Option<&str> = None;
    for line in ports.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "Hardware Port" => port = Some(value.trim()),
            "Device" if value.trim() == device => {
                let name = port?.to_ascii_lowercase();
                return Some(if name.contains("wi-fi") || name.contains("airport") {
                    Link::WiFi
                } else if name.contains("ethernet") || name.contains("lan") {
                    Link::Ethernet
                } else if name.contains("iphone") || name.contains("modem") {
                    Link::Cellular
                } else {
                    Link::Other
                });
            }
            _ => {}
        }
    }
    None
}

/// One block of `ifconfig`: the card, as `ifconfig` alone says it.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Card {
    pub name: String,
    pub loopback: bool,
    pub up: bool,
    pub mtu: Option<u32>,
    pub mac: Option<String>,
    pub ipv4: Vec<std::net::Ipv4Addr>,
    pub ipv6: Vec<std::net::Ipv6Addr>,
    pub speed_mbps: Option<u64>,
}

/// `ifconfig`: a block per card, `en0: flags=8863<UP,…,RUNNING,…> mtu 1500`,
/// then indented `ether`, `inet`, `inet6`, `media:` and `status:` lines.
pub(crate) fn ifconfig_cards(text: &str) -> Vec<Card> {
    let mut out: Vec<Card> = Vec::new();
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace)
            && let Some((name, rest)) = line.split_once(": ")
        {
            let flags = rest.split(['<', '>']).nth(1).unwrap_or("");
            out.push(Card {
                name: name.to_string(),
                loopback: flags.split(',').any(|f| f == "LOOPBACK"),
                up: flags.split(',').any(|f| f == "UP"),
                mtu: rest
                    .split_whitespace()
                    .skip_while(|w| *w != "mtu")
                    .nth(1)
                    .and_then(|m| m.parse().ok()),
                ..Default::default()
            });
            continue;
        }
        let Some(card) = out.last_mut() else { continue };
        let mut words = line.split_whitespace();
        match words.next() {
            Some("ether") => card.mac = words.next().map(str::to_lowercase),
            Some("inet") => card.ipv4.extend(
                words
                    .next()
                    .and_then(|a| a.parse::<std::net::Ipv4Addr>().ok()),
            ),
            Some("inet6") => card.ipv6.extend(
                words
                    .next()
                    .and_then(|a| a.split('%').next()?.parse::<std::net::Ipv6Addr>().ok()),
            ),
            Some("status:") => card.up &= words.next() == Some("active"),
            Some("media:") => {
                // `autoselect (1000baseT <full-duplex>)`, `10Gbase-T`.
                card.speed_mbps = line.split(['(', ' ']).find_map(|w| {
                    let digits = w.split("base").next().filter(|_| w.contains("base"))?;
                    if let Some(g) = digits.strip_suffix('G') {
                        g.parse::<u64>().ok().map(|g| g * 1000)
                    } else {
                        digits.parse().ok()
                    }
                });
            }
            _ => {}
        }
    }
    out
}

/// `route -n get default`: `gateway: 192.168.1.1`.
pub(crate) fn default_gateway(route: &str) -> Option<std::net::IpAddr> {
    route.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == "gateway")
            .then(|| value.trim().parse().ok())
            .flatten()
    })
}

/// `netstat -ib`: the `<Link#n>` row of `card`, bytes in and out.
pub(crate) fn netstat_bytes(table: &str, card: &str) -> Option<(u64, u64)> {
    table.lines().find_map(|line| {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 || f[0] != card || !f[2].starts_with("<Link#") {
            return None;
        }
        // Without an address, the columns after it move left by one.
        let (i, o) = if f.len() >= 11 { (6, 9) } else { (5, 8) };
        Some((f[i].parse().ok()?, f[o].parse().ok()?))
    })
}

/// `system_profiler SPAirPortDataType`: the block under
/// `Current Network Information:` (its first line is the network's name).
pub(crate) fn airport(text: &str) -> Option<WiFi> {
    let mut lines = text
        .lines()
        .skip_while(|l| l.trim() != "Current Network Information:")
        .skip(1);
    let name = lines.next()?.trim().strip_suffix(':')?.to_string();
    let mut wifi = WiFi {
        ssid: (!name.is_empty() && name != "<redacted>").then_some(name),
        ..Default::default()
    };
    for line in lines {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Channel" => {
                let channel: Option<u32> =
                    value.split_whitespace().next().and_then(|c| c.parse().ok());
                wifi.channel = channel;
                wifi.frequency_mhz = channel.map(|c| {
                    if value.contains("6GHz") {
                        5950 + 5 * c
                    } else if value.contains("5GHz") {
                        5000 + 5 * c
                    } else if c == 14 {
                        2484
                    } else {
                        2407 + 5 * c
                    }
                });
            }
            "Security" => wifi.security = Some(value.to_string()),
            "Signal / Noise" => {
                wifi.signal_dbm = value.split_whitespace().next().and_then(|d| d.parse().ok());
                wifi.quality = wifi.signal_dbm.map(quality_of);
            }
            "Transmit Rate" => wifi.rate_mbps = value.parse().ok(),
            // The next block (other networks) starts.
            "Other Local Wi-Fi Networks" => break,
            _ => {}
        }
    }
    Some(wifi)
}

pub fn interfaces() -> Result<Vec<Interface>, OsError> {
    let text = said("ifconfig", &[])
        .ok_or_else(|| OsError::Platform("`ifconfig` did not answer".to_string()))?;
    let route = said("route", &["-n", "get", "default"]).unwrap_or_default();
    let default = default_interface(&route).map(str::to_string);
    let ports = said("networksetup", &["-listallhardwareports"]).unwrap_or_default();
    let counters = said("netstat", &["-ib"]).unwrap_or_default();
    let mut airport_read: Option<Option<WiFi>> = None;
    let mut out = Vec::new();
    for card in ifconfig_cards(&text).into_iter().filter(|c| !c.loopback) {
        let link = port_of(&ports, &card.name).unwrap_or_else(|| link_from_name(&card.name));
        let is_default = default.as_deref() == Some(card.name.as_str());
        let wifi = (link == Link::WiFi && card.up)
            .then(|| {
                airport_read
                    .get_or_insert_with(|| {
                        said("system_profiler", &["SPAirPortDataType"]).and_then(|t| airport(&t))
                    })
                    .clone()
            })
            .flatten();
        let bytes = netstat_bytes(&counters, &card.name);
        out.push(Interface {
            description: card.name.clone(),
            link,
            up: card.up,
            default_route: is_default,
            mac: card.mac,
            ipv4: card.ipv4,
            ipv6: card.ipv6,
            gateway: is_default.then(|| default_gateway(&route)).flatten(),
            mtu: card.mtu,
            speed_mbps: card.speed_mbps,
            received_bytes: bytes.map(|b| b.0),
            sent_bytes: bytes.map(|b| b.1),
            wifi,
            name: card.name,
        });
    }
    out.sort_by(|a, b| {
        b.default_route
            .cmp(&a.default_route)
            .then(a.name.cmp(&b.name))
    });
    Ok(out)
}

pub fn network() -> Result<Network, OsError> {
    let route = said("route", &["-n", "get", "default"]).unwrap_or_default();
    let Some(interface) = default_interface(&route) else {
        return Ok(Network {
            reach: Reach::Offline,
            link: Link::Unknown,
        });
    };
    let link = said("networksetup", &["-listallhardwareports"])
        .and_then(|ports| port_of(&ports, interface))
        .unwrap_or_else(|| link_from_name(interface));
    Ok(Network {
        reach: Reach::Online,
        link,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const IFCONFIG: &str = "lo0: flags=8049<UP,LOOPBACK,RUNNING,MULTICAST> mtu 16384\n\tinet 127.0.0.1 netmask 0xff000000\nen0: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500\n\tether A4:83:e7:01:02:03\n\tinet6 fe80::1c2b:3d4e:5f60:7182%en0 prefixlen 64 secured scopeid 0x6\n\tinet 192.168.1.20 netmask 0xffffff00 broadcast 192.168.1.255\n\tmedia: autoselect\n\tstatus: active\nen1: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500\n\tether 00:11:22:33:44:55\n\tmedia: autoselect (1000baseT <full-duplex>)\n\tstatus: inactive\n";

    #[test]
    fn ifconfig_says_each_card() {
        let cards = ifconfig_cards(IFCONFIG);
        assert_eq!(cards.len(), 3);
        assert!(cards[0].loopback);
        let en0 = &cards[1];
        assert_eq!(
            (en0.name.as_str(), en0.up, en0.mtu),
            ("en0", true, Some(1500))
        );
        assert_eq!(en0.mac.as_deref(), Some("a4:83:e7:01:02:03"));
        assert_eq!(en0.ipv4, vec![std::net::Ipv4Addr::new(192, 168, 1, 20)]);
        assert_eq!(en0.ipv6.len(), 1);
        assert_eq!((cards[2].up, cards[2].speed_mbps), (false, Some(1000)));
    }

    #[test]
    fn the_gateway_and_the_counters() {
        let route = "   route to: default\ndestination: default\n    gateway: 192.168.1.1\n  interface: en0\n";
        assert_eq!(default_gateway(route), Some("192.168.1.1".parse().unwrap()));
        let netstat = "Name       Mtu   Network       Address            Ipkts Ierrs     Ibytes    Opkts Oerrs     Obytes  Coll\nen0        1500  <Link#6>    a4:83:e7:01:02:03  123     0     456789     321     0      98765     0\nutun0      1380  <Link#9>                         5     0        500        6     0        600     0\n";
        assert_eq!(netstat_bytes(netstat, "en0"), Some((456789, 98765)));
        assert_eq!(netstat_bytes(netstat, "utun0"), Some((500, 600)));
    }

    #[test]
    fn system_profiler_says_the_wifi() {
        let text = "Wi-Fi:\n\n      Interfaces:\n        en0:\n          Status: Connected\n          Current Network Information:\n            Home 5G:\n              PHY Mode: 802.11ac\n              Channel: 36 (5GHz, 80MHz)\n              Security: WPA2 Personal\n              Signal / Noise: -55 dBm / -89 dBm\n              Transmit Rate: 866\n          Other Local Wi-Fi Networks:\n            Next:\n              Channel: 6 (2GHz, 20MHz)\n";
        let w = airport(text).unwrap();
        assert_eq!(w.ssid.as_deref(), Some("Home 5G"));
        assert_eq!(
            (w.channel, w.frequency_mhz, w.signal_dbm, w.rate_mbps),
            (Some(36), Some(5180), Some(-55), Some(866))
        );
        assert_eq!(w.security.as_deref(), Some("WPA2 Personal"));
        assert_eq!(w.band(), Some(crate::net::Band::Ghz5));
    }

    #[test]
    fn the_interface_is_read_out_of_the_route() {
        let route = "   route to: default\ndestination: default\n   gateway: 192.168.1.1\n  \
                     interface: en0\n";
        assert_eq!(default_interface(route), Some("en0"));
        assert_eq!(default_interface(""), None);
        assert_eq!(default_interface("route: writing to routing socket"), None);
    }

    #[test]
    fn en0_is_wifi_or_ethernet_by_the_table_not_by_its_name() {
        let ports = concat!(
            "Hardware Port: Wi-Fi\nDevice: en0\nEthernet Address: 00:00\n\n",
            "Hardware Port: Thunderbolt Ethernet\nDevice: en5\nEthernet Address: 00:01\n"
        );
        assert_eq!(port_of(ports, "en0"), Some(Link::WiFi));
        assert_eq!(port_of(ports, "en5"), Some(Link::Ethernet));
        assert_eq!(
            port_of(ports, "en9"),
            None,
            "a device not listed is not guessed"
        );
        // And the name alone would have been wrong:
        assert_eq!(link_from_name("en0"), Link::Ethernet);
    }
}

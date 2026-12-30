//! Le réseau, sous Linux : la table de routage et `/sys/class/net`.
//!
//! # Vérifié à la compilation, jamais lancé
//!
//! `cargo check --target x86_64-unknown-linux-gnu` seulement ; les deux
//! lectures (`/proc/net/route` et le nom de l'interface) ont leurs
//! tests, qui tournent partout. Rien n'a été lu sur une vraie machine.
//!
//! # Ce qui est lu, et ce qui ne peut pas l'être
//!
//! Une route par défaut dans `/proc/net/route` veut dire qu'il existe
//! un chemin vers l'extérieur ; son interface donne le genre de lien.
//! C'est tout ce que le noyau sait sans parler à personne.
//!
//! Ce que cela ne dit pas : si l'Internet *répond*. `Reach::Online` est
//! donc rendu dès qu'une route par défaut existe, et un portail captif
//! d'hôtel passera pour « en ligne » ici alors que Windows, lui, le
//! verrait. NetworkManager le sait, mais toutes les distributions ne
//! l'ont pas, et une absence de NetworkManager ne doit pas devenir une
//! absence de réseau.

#[cfg(target_os = "linux")]
use std::net::Ipv6Addr;
use std::net::{IpAddr, Ipv4Addr};

use crate::error::OsError;
use crate::net::{Interface, Link, Network, Reach, WiFi, channel_of, link_from_name, quality_of};

/// L'interface de la route par défaut dans `/proc/net/route`.
///
/// Le format : une ligne d'en-tête, puis une ligne par route — le nom
/// de l'interface, la destination en hexadécimal (`00000000` est la
/// route par défaut), la passerelle, les drapeaux.
pub(crate) fn default_route(table: &str) -> Option<&str> {
    table.lines().skip(1).find_map(|line| {
        let mut fields = line.split_whitespace();
        let interface = fields.next()?;
        let destination = fields.next()?;
        (destination == "00000000").then_some(interface)
    })
}

/// Le genre de lien de cette interface : son nom, corrigé par la
/// présence du répertoire `wireless` que le noyau crée pour toute carte
/// sans fil.
pub(crate) fn link_of(interface: &str, wireless: bool) -> Link {
    if wireless {
        Link::WiFi
    } else {
        link_from_name(interface)
    }
}

/// S'il reste un réseau local : une interface autre que la boucle
/// locale, et montée.
fn local_network() -> bool {
    let Ok(all) = std::fs::read_dir("/sys/class/net") else {
        return false;
    };
    all.flatten().any(|entry| {
        entry.file_name() != "lo"
            && std::fs::read_to_string(entry.path().join("operstate"))
                .is_ok_and(|state| state.trim() == "up")
    })
}

pub fn network() -> Result<Network, OsError> {
    let table = std::fs::read_to_string("/proc/net/route")
        .map_err(|error| OsError::Platform(format!("/proc/net/route: {error}")))?;
    let Some(interface) = default_route(&table) else {
        return Ok(Network {
            reach: if local_network() {
                Reach::Local
            } else {
                Reach::Offline
            },
            link: Link::Unknown,
        });
    };
    let wireless = std::path::Path::new("/sys/class/net")
        .join(interface)
        .join("wireless")
        .exists();
    Ok(Network {
        reach: Reach::Online,
        link: link_of(interface, wireless),
    })
}

/// La passerelle de la route par défaut de `interface` dans
/// `/proc/net/route` (en hexadécimal, octets à l'envers).
pub(crate) fn gateway_of(table: &str, interface: &str) -> Option<Ipv4Addr> {
    table.lines().skip(1).find_map(|line| {
        let f: Vec<&str> = line.split_whitespace().collect();
        (f.len() > 2 && f[0] == interface && f[1] == "00000000")
            .then(|| u32::from_str_radix(f[2], 16).ok())
            .flatten()
            .map(|g| Ipv4Addr::from(g.swap_bytes()))
            .filter(|g| !g.is_unspecified())
    })
}

/// Le signal de `interface` dans `/proc/net/wireless`, en dBm.
pub(crate) fn wireless_signal(table: &str, interface: &str) -> Option<i32> {
    table.lines().skip(2).find_map(|line| {
        let (name, rest) = line.split_once(':')?;
        if name.trim() != interface {
            return None;
        }
        let level: f64 = rest
            .split_whitespace()
            .nth(2)?
            .trim_end_matches('.')
            .parse()
            .ok()?;
        // Certains pilotes donnent 0..=255 au lieu de dBm.
        Some(if level > 0.0 {
            level as i32 - 256
        } else {
            level as i32
        })
    })
}

/// Les champs d'une ligne de `nmcli -t` : `:` sépare, `\:` est un `:`.
pub(crate) fn terse_fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    out.last_mut().unwrap().push(next);
                }
            }
            ':' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// Le réseau en cours (`*` en tête) de
/// `nmcli -t -f IN-USE,SSID,BSSID,FREQ,CHAN,RATE,SIGNAL,SECURITY dev wifi list ifname X`.
pub(crate) fn nmcli_wifi(listing: &str) -> Option<WiFi> {
    listing
        .lines()
        .map(terse_fields)
        .find(|f| f.len() >= 8 && f[0] == "*")
        .map(|f| {
            let number = |s: &str| {
                s.split_whitespace()
                    .next()
                    .and_then(|n| n.parse::<u32>().ok())
            };
            let freq = number(&f[3]);
            WiFi {
                ssid: Some(f[1].clone()).filter(|s| !s.is_empty()),
                bssid: Some(f[2].to_lowercase()).filter(|s| !s.is_empty()),
                frequency_mhz: freq,
                channel: number(&f[4]).or_else(|| channel_of(freq?)),
                signal_dbm: None,
                quality: number(&f[6]).map(|q| q.min(100) as u8),
                security: Some(if f[7].is_empty() {
                    "open".to_string()
                } else {
                    f[7].clone()
                }),
                rate_mbps: number(&f[5]),
            }
        })
}

/// `iw dev X link` : `SSID: …`, `freq: 2437`, `signal: -52 dBm`, `tx bitrate: 130.0 MBit/s`.
pub(crate) fn iw_link(text: &str) -> Option<WiFi> {
    let first = text.lines().next()?;
    let bssid = first
        .strip_prefix("Connected to ")?
        .split_whitespace()
        .next()
        .map(str::to_lowercase);
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().to_string()))
    };
    let freq = field("freq:").and_then(|v| v.split('.').next()?.parse().ok());
    let signal = field("signal:").and_then(|v| v.split_whitespace().next()?.parse().ok());
    let rate = field("tx bitrate:")
        .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
        .map(|r| r as u32);
    Some(WiFi {
        ssid: field("SSID:"),
        bssid,
        frequency_mhz: freq,
        channel: freq.and_then(channel_of),
        signal_dbm: signal,
        quality: signal.map(quality_of),
        security: None,
        rate_mbps: rate,
    })
}

fn said(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn wifi_of(interface: &str, wireless_table: &str) -> WiFi {
    let mut wifi = said(
        "nmcli",
        &[
            "-t",
            "-f",
            "IN-USE,SSID,BSSID,FREQ,CHAN,RATE,SIGNAL,SECURITY",
            "dev",
            "wifi",
            "list",
            "ifname",
            interface,
            "--rescan",
            "no",
        ],
    )
    .and_then(|l| nmcli_wifi(&l))
    .or_else(|| said("iw", &["dev", interface, "link"]).and_then(|l| iw_link(&l)))
    .unwrap_or_default();
    if let Some(dbm) = wireless_signal(wireless_table, interface) {
        wifi.signal_dbm.get_or_insert(dbm);
        wifi.quality.get_or_insert(quality_of(dbm));
    }
    wifi
}

/// Les adresses de chaque carte (`getifaddrs`).
#[cfg(target_os = "linux")]
fn addresses() -> std::collections::HashMap<String, Vec<IpAddr>> {
    let mut out: std::collections::HashMap<String, Vec<IpAddr>> = Default::default();
    // SAFETY: la liste est lue puis rendue par `freeifaddrs`, une fois.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return out;
        }
        let mut at = list;
        while !at.is_null() {
            let entry = &*at;
            at = entry.ifa_next;
            if entry.ifa_addr.is_null() || entry.ifa_name.is_null() {
                continue;
            }
            let name = std::ffi::CStr::from_ptr(entry.ifa_name)
                .to_string_lossy()
                .into_owned();
            let ip = match (*entry.ifa_addr).sa_family as i32 {
                libc::AF_INET => {
                    let a = &*(entry.ifa_addr as *const libc::sockaddr_in);
                    IpAddr::V4(Ipv4Addr::from(u32::from_be(a.sin_addr.s_addr)))
                }
                libc::AF_INET6 => {
                    let a = &*(entry.ifa_addr as *const libc::sockaddr_in6);
                    IpAddr::V6(Ipv6Addr::from(a.sin6_addr.s6_addr))
                }
                _ => continue,
            };
            out.entry(name).or_default().push(ip);
        }
        libc::freeifaddrs(list);
    }
    out
}

#[cfg(not(target_os = "linux"))]
fn addresses() -> std::collections::HashMap<String, Vec<IpAddr>> {
    Default::default()
}

pub fn interfaces() -> Result<Vec<Interface>, OsError> {
    let dir = std::path::Path::new("/sys/class/net");
    let all = std::fs::read_dir(dir)
        .map_err(|error| OsError::Platform(format!("/sys/class/net: {error}")))?;
    let route = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    let wireless = std::fs::read_to_string("/proc/net/wireless").unwrap_or_default();
    let default = default_route(&route).map(str::to_string);
    let mut addresses = addresses();
    let mut out = Vec::new();
    for entry in all.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let base = dir.join(&name);
        let read = |file: &str| {
            std::fs::read_to_string(base.join(file))
                .ok()
                .map(|s| s.trim().to_string())
        };
        // La boucle locale (type 772) n'est pas une carte.
        if name == "lo" || read("type").as_deref() == Some("772") {
            continue;
        }
        let is_wireless = base.join("wireless").exists() || base.join("phy80211").exists();
        let up = read("operstate").as_deref() == Some("up");
        let ips = addresses.remove(&name).unwrap_or_default();
        out.push(Interface {
            description: name.clone(),
            link: link_of(&name, is_wireless),
            up,
            default_route: default.as_deref() == Some(name.as_str()),
            mac: read("address").filter(|m| !m.is_empty() && m != "00:00:00:00:00:00"),
            ipv4: ips
                .iter()
                .filter_map(|i| match i {
                    IpAddr::V4(a) => Some(*a),
                    _ => None,
                })
                .collect(),
            ipv6: ips
                .iter()
                .filter_map(|i| match i {
                    IpAddr::V6(a) => Some(*a),
                    _ => None,
                })
                .collect(),
            gateway: gateway_of(&route, &name).map(IpAddr::V4),
            mtu: read("mtu").and_then(|m| m.parse().ok()),
            // `speed` vaut -1 (ou une erreur de lecture) quand rien n'est branché.
            speed_mbps: read("speed")
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|s| *s > 0)
                .map(|s| s as u64),
            received_bytes: read("statistics/rx_bytes").and_then(|b| b.parse().ok()),
            sent_bytes: read("statistics/tx_bytes").and_then(|b| b.parse().ok()),
            wifi: (is_wireless && up).then(|| wifi_of(&name, &wireless)),
            name,
        });
    }
    out.sort_by(|a, b| {
        b.default_route
            .cmp(&a.default_route)
            .then(a.name.cmp(&b.name))
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gateway_is_read_backwards() {
        assert_eq!(
            gateway_of(TABLE, "wlp2s0"),
            Some(Ipv4Addr::new(192, 168, 1, 1))
        );
        assert_eq!(gateway_of(TABLE, "enp3s0"), None);
    }

    #[test]
    fn the_kernel_says_the_signal() {
        let table = "Inter-| sta-|   Quality        |   Discarded packets               | Missed | WE\n face | tus | link level noise |  nwid  crypt   frag  retry   misc | beacon | 22\n  wlo1: 0000   51.  -59.  -256        0      0      0    251  19489        0\n";
        assert_eq!(wireless_signal(table, "wlo1"), Some(-59));
        assert_eq!(wireless_signal(table, "wlan0"), None);
    }

    #[test]
    fn nmcli_names_the_network_in_use() {
        let listing = " :Other:44\\:F9\\:72\\:00\\:3B\\:09:2457 MHz:10:270 Mbit/s:40:\n*:Home 5G:50\\:5D\\:7A\\:12\\:33\\:E0:5180 MHz:36:866 Mbit/s:61:WPA2 WPA3\n";
        let w = nmcli_wifi(listing).unwrap();
        assert_eq!(w.ssid.as_deref(), Some("Home 5G"));
        assert_eq!(w.bssid.as_deref(), Some("50:5d:7a:12:33:e0"));
        assert_eq!(
            (w.frequency_mhz, w.channel, w.rate_mbps, w.quality),
            (Some(5180), Some(36), Some(866), Some(61))
        );
        assert_eq!(w.band(), Some(crate::net::Band::Ghz5));
        assert_eq!(w.security.as_deref(), Some("WPA2 WPA3"));
        assert!(nmcli_wifi(" :Other:x:2457 MHz:10:270 Mbit/s:40:\n").is_none());
    }

    #[test]
    fn iw_says_the_link() {
        let text = "Connected to 50:5D:7a:12:33:e0 (on wlo1)\n\tSSID: Café\n\tfreq: 2437.0\n\tsignal: -52 dBm\n\ttx bitrate: 130.0 MBit/s MCS 15\n";
        let w = iw_link(text).unwrap();
        assert_eq!(w.ssid.as_deref(), Some("Café"));
        assert_eq!(
            (w.frequency_mhz, w.channel, w.signal_dbm, w.rate_mbps),
            (Some(2437), Some(6), Some(-52), Some(130))
        );
        assert!(iw_link("Not connected.\n").is_none());
    }

    const TABLE: &str = concat!(
        "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n",
        "enp3s0\t0000A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\n",
        "wlp2s0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\n"
    );

    #[test]
    fn the_default_route_is_the_one_to_nowhere_in_particular() {
        assert_eq!(default_route(TABLE), Some("wlp2s0"));
        assert_eq!(default_route("Iface\tDestination\n"), None);
        assert_eq!(
            default_route(""),
            None,
            "an empty table has no header either"
        );
    }

    #[test]
    fn the_kernels_wireless_directory_overrules_the_name() {
        // Un pont qui porte en fait du Wi-Fi : seul le répertoire le dit.
        assert_eq!(link_of("br0", true), Link::WiFi);
        assert_eq!(link_of("br0", false), Link::Other);
        assert_eq!(link_of("enp3s0", false), Link::Ethernet);
    }
}

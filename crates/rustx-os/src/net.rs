//! Si la machine est en ligne, et par quoi.
//!
//! Une page a `navigator.onLine`, qui ne dit qu'une chose et la dit
//! mal : il est vrai dès qu'une carte réseau est branchée, routeur
//! injoignable compris. Ce que dit ce fichier est ce que le système
//! sait vraiment — il tient cette information pour ses propres icônes
//! de barre des tâches — et par quel genre de lien, parce qu'une
//! application qui synchronise des gigaoctets n'a pas à le faire sur
//! une connexion mobile.
//!
//! Aucune requête n'est faite : c'est une lecture, et une lecture
//! rapide. Rien ici ne garantit qu'un serveur précis répond — seul un
//! appel à ce serveur le dit.

use crate::error::OsError;

/// Jusqu'où la machine atteint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Rien : aucune carte ne porte de réseau utilisable.
    Offline,
    /// Le réseau local seulement — branché, mais pas de route vers
    /// l'extérieur. Un hotspot de hôtel avant qu'on s'y identifie est
    /// exactement cela, et c'est la panne qu'un simple `onLine` ne voit
    /// pas.
    Local,
    /// L'Internet.
    Online,
}

impl Reach {
    /// Si quelque chose passe, local ou non.
    pub fn connected(self) -> bool {
        self != Self::Offline
    }
}

/// Par quoi elle y est.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Ethernet,
    WiFi,
    /// Un modem mobile, ou un téléphone en partage de connexion reconnu
    /// comme tel.
    Cellular,
    /// Autre chose de connu : un pont, un VPN, un lien série.
    Other,
    /// Le système ne l'a pas dit. Distinct de [`Link::Other`] : l'un est
    /// une réponse, l'autre son absence.
    Unknown,
}

impl Link {
    /// Si l'utilisateur paie probablement au volume. `false` pour
    /// `Unknown` : facturer quelqu'un par défaut est pire que de
    /// télécharger de trop.
    pub fn metered(self) -> bool {
        self == Self::Cellular
    }
}

/// L'état du réseau, maintenant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    pub reach: Reach,
    pub link: Link,
}

/// Le lire.
///
/// ```no_run
/// let metered = rustx_os::net::network()?.link.metered();
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn network() -> Result<Network, OsError> {
    crate::blocking::waiting("the state of the network");
    crate::platform::net::network()
}

/// Si l'Internet est joignable — le raccourci que la plupart des
/// appelants veulent.
///
/// ```no_run
/// if !rustx_os::net::online()? {
///     println!("offline: changes are kept for later");
/// }
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn online() -> Result<bool, OsError> {
    Ok(network()?.reach == Reach::Online)
}

/// Une carte réseau de la machine (la boucle locale exceptée), telle
/// qu'elle est maintenant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    /// Le nom du système : `wlo1`, `enp3s0` (Linux), `en0` (macOS),
    /// `Wi-Fi` (Windows, son nom d'affichage).
    pub name: String,
    /// Ce qu'une personne lit, quand le système le dit : le modèle de la
    /// carte sous Windows (`Intel(R) Wi-Fi 6 AX201`), le nom sinon.
    pub description: String,
    pub link: Link,
    /// Montée et porteuse présente.
    pub up: bool,
    /// Celle par laquelle passe la route par défaut.
    pub default_route: bool,
    /// L'adresse matérielle, `aa:bb:cc:dd:ee:ff`.
    pub mac: Option<String>,
    pub ipv4: Vec<std::net::Ipv4Addr>,
    pub ipv6: Vec<std::net::Ipv6Addr>,
    /// La passerelle de sa route par défaut.
    pub gateway: Option<std::net::IpAddr>,
    pub mtu: Option<u32>,
    /// Le débit négocié, en Mbit/s (celui du Wi-Fi est dans [`WiFi::rate_mbps`]
    /// quand la carte ne le donne pas ici).
    pub speed_mbps: Option<u64>,
    /// Octets reçus et envoyés depuis que la carte est montée.
    pub received_bytes: Option<u64>,
    pub sent_bytes: Option<u64>,
    /// Le réseau sans fil auquel elle est associée.
    pub wifi: Option<WiFi>,
}

/// Le réseau Wi-Fi d'une carte.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WiFi {
    /// Le nom du réseau. `None` quand le système le cache (macOS 14+ sans
    /// la permission de localisation).
    pub ssid: Option<String>,
    /// Le point d'accès, `aa:bb:cc:dd:ee:ff`.
    pub bssid: Option<String>,
    pub frequency_mhz: Option<u32>,
    pub channel: Option<u32>,
    /// La puissance reçue, en dBm (−30 excellent, −90 inutilisable).
    pub signal_dbm: Option<i32>,
    /// La même, de 0 à 100, comme les icônes du système la montrent.
    pub quality: Option<u8>,
    /// `WPA2`, `WPA3`, `WPA2 WPA3`, `open`…, comme le système le dit.
    pub security: Option<String>,
    /// Le débit de la liaison, en Mbit/s.
    pub rate_mbps: Option<u32>,
}

/// La bande d'une fréquence Wi-Fi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Band {
    /// 2,4 GHz : porte loin, débit modeste, encombrée.
    Ghz2_4,
    Ghz5,
    /// Wi-Fi 6E et 7.
    Ghz6,
    /// 802.11ad/ay.
    Ghz60,
}

impl std::fmt::Display for Band {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::Ghz2_4 => "2.4 GHz",
            Self::Ghz5 => "5 GHz",
            Self::Ghz6 => "6 GHz",
            Self::Ghz60 => "60 GHz",
        })
    }
}

impl Band {
    /// La bande de `mhz`, ou `None` hors des bandes Wi-Fi.
    pub fn of(mhz: u32) -> Option<Self> {
        match mhz {
            2400..=2500 => Some(Self::Ghz2_4),
            4900..=5895 => Some(Self::Ghz5),
            5925..=7125 => Some(Self::Ghz6),
            57000..=71000 => Some(Self::Ghz60),
            _ => None,
        }
    }
}

impl WiFi {
    /// La bande de sa fréquence.
    pub fn band(&self) -> Option<Band> {
        Band::of(self.frequency_mhz?)
    }
}

/// Le canal IEEE d'une fréquence (802.11, annexe E).
pub fn channel_of(mhz: u32) -> Option<u32> {
    match mhz {
        2484 => Some(14),
        2412..=2472 => Some((mhz - 2407) / 5),
        5955..=7115 => Some((mhz - 5950) / 5),
        5000..=5895 => Some((mhz - 5000) / 5),
        4910..=4980 => Some((mhz - 4000) / 5),
        _ => None,
    }
}

/// Une puissance en dBm sur 0–100 : −100 dBm est 0, −50 et au-delà 100
/// (la règle de Windows et de NetworkManager).
pub fn quality_of(dbm: i32) -> u8 {
    ((dbm.clamp(-100, -50) + 100) * 2) as u8
}

/// Les cartes réseau de la machine, boucle locale exceptée : genre de
/// lien, adresses, passerelle, débit, compteurs, et le Wi-Fi associé.
///
/// ```no_run
/// for card in rustx_os::net::interfaces()? {
///     if let Some(wifi) = &card.wifi {
///         println!("{}: {:?} on {:?}, {:?} dBm", card.name, wifi.ssid, wifi.band(), wifi.signal_dbm);
///     }
/// }
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn interfaces() -> Result<Vec<Interface>, OsError> {
    crate::blocking::waiting("the list of network interfaces");
    crate::platform::net::interfaces()
}

/// Le Wi-Fi auquel la machine est associée, s'il y en a un (celui de la
/// route par défaut d'abord).
pub fn wifi() -> Result<Option<WiFi>, OsError> {
    let mut all = interfaces()?;
    all.sort_by_key(|i| !i.default_route);
    Ok(all.into_iter().find_map(|i| i.wifi))
}

// Les deux Unix ; Windows lit un `IfType` de l'IANA.
#[cfg_attr(windows, allow(dead_code))]
/// Le genre de lien que porte un nom d'interface Unix.
///
/// Les préfixes sont les conventions des deux systèmes : `wl` est la
/// nomenclature prévisible de `systemd` (`wlan`, l'ancienne), `en` est
/// macOS et `systemd` pour Ethernet, `eth` l'ancienne, `ww`/`wwan` et
/// `pdp_ip` (macOS) un modem mobile. Un nom inconnu n'est pas deviné.
pub(crate) fn link_from_name(name: &str) -> Link {
    let name = name.trim();
    if name.starts_with("wl") || name.starts_with("wifi") {
        Link::WiFi
    } else if name.starts_with("ww") || name.starts_with("pdp_ip") || name.starts_with("rmnet") {
        Link::Cellular
    } else if name.starts_with("en") || name.starts_with("eth") {
        // `en` sous macOS est aussi le nom du Wi-Fi (`en0` sur un
        // portable) : la plateforme corrige quand elle sait, et
        // Ethernet est ce que le nom dit à lui seul.
        Link::Ethernet
    } else if name.is_empty() {
        Link::Unknown
    } else {
        Link::Other
    }
}

/// The whole body of a `GET`, through the system's client (`curl` or
/// `wget` on Unix, WinHTTP on Windows). Blocks: call it off the UI thread.
pub fn get(url: &str, agent: &str) -> Result<Vec<u8>, OsError> {
    crate::platform::http::get(url, agent)
}

/// What a `GET` answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// 2xx, or 304 to a conditional request.
    pub status: u16,
    /// Names in lower case, in the order they came.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Answer {
    /// The first header of this name (lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// A `GET` with request headers of its own (`If-None-Match`, …), answered
/// with its status and headers. An error status other than 304 is an error.
pub fn get_with(url: &str, agent: &str, headers: &[(&str, &str)]) -> Result<Answer, OsError> {
    crate::platform::http::get_with(url, agent, headers)
}

/// `Name: value` per header, a line break in either refused: it would be a
/// second header the caller never wrote.
pub(crate) fn header_lines(headers: &[(&str, &str)]) -> Result<Vec<String>, OsError> {
    headers
        .iter()
        .map(|(name, value)| {
            if format!("{name}{value}").contains(['\r', '\n']) || name.contains(':') {
                Err(OsError::Failed(format!(
                    "the header `{name}` is not one line"
                )))
            } else {
                Ok(format!("{name}: {value}"))
            }
        })
        .collect()
}

/// The status and headers of the last response in `raw` (redirects write
/// one block each, a blank line apart).
pub(crate) fn parse_head(raw: &str) -> Option<(u16, Vec<(String, String)>)> {
    let block = raw
        .split("\r\n\r\n")
        .flat_map(|block| block.split("\n\n"))
        .filter(|block| block.trim_start().starts_with("HTTP/"))
        .last()?;
    let mut lines = block.trim_start().lines();
    let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    Some((status, headers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_response_of_a_redirect_is_the_one_read() {
        let raw = "HTTP/1.1 301 Moved\r\nLocation: /b\r\n\r\nHTTP/2 304 \r\nETag: \"x\"\r\nCache-Control: max-age=60\r\n\r\n";
        let (status, headers) = parse_head(raw).expect("a head");
        assert_eq!(status, 304);
        assert_eq!(
            headers,
            vec![
                ("etag".to_string(), "\"x\"".to_string()),
                ("cache-control".to_string(), "max-age=60".to_string())
            ]
        );
        assert!(header_lines(&[("If-None-Match", "a\r\nX: y")]).is_err());
    }

    #[test]
    fn a_conditional_get_is_answered_with_its_status_and_headers() {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("an address").port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut socket, _)) = listener.accept() else {
                    return;
                };
                let mut request = [0_u8; 2048];
                let read = socket.read(&mut request).unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..read]).to_ascii_lowercase();
                let answer: &[u8] = if request.contains("if-none-match: \"v1\"") {
                    b"HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nContent-Length: 0\r\n\r\n"
                } else {
                    b"HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nCache-Control: max-age=5\r\nContent-Length: 2\r\n\r\nhi"
                };
                let _ = socket.write_all(answer);
            }
        });
        let url = format!("http://127.0.0.1:{port}/f");
        let first = match get_with(&url, "test", &[]) {
            Ok(answer) => answer,
            // No curl and no wget: nothing to ask.
            Err(refused) => return assert!(refused.to_string().contains("installed")),
        };
        assert_eq!((first.status, first.body.as_slice()), (200, &b"hi"[..]));
        assert_eq!(first.header("cache-control"), Some("max-age=5"));
        let second = get_with(&url, "test", &[("If-None-Match", "\"v1\"")]).expect("asked");
        assert_eq!((second.status, second.body.len()), (304, 0));
    }

    #[test]
    fn a_frequency_has_a_band_and_a_channel() {
        assert_eq!(Band::of(2437), Some(Band::Ghz2_4));
        assert_eq!(channel_of(2437), Some(6));
        assert_eq!(channel_of(2484), Some(14));
        assert_eq!(Band::of(5180), Some(Band::Ghz5));
        assert_eq!(channel_of(5180), Some(36));
        assert_eq!(Band::of(5975), Some(Band::Ghz6));
        assert_eq!(channel_of(5975), Some(5));
        assert_eq!(Band::of(900), None);
        assert_eq!(Band::Ghz2_4.to_string(), "2.4 GHz");
    }

    #[test]
    fn a_signal_reads_as_a_percentage() {
        assert_eq!(quality_of(-40), 100);
        assert_eq!(quality_of(-59), 82);
        assert_eq!(quality_of(-100), 0);
        assert_eq!(quality_of(-120), 0);
    }

    #[test]
    fn this_machine_lists_its_cards_or_refuses_by_name() {
        match interfaces() {
            Ok(all) => {
                for card in &all {
                    assert!(!card.name.is_empty());
                    if let Some(w) = &card.wifi {
                        assert!(w.quality.is_none_or(|q| q <= 100));
                    }
                }
            }
            Err(refused) => assert!(!refused.to_string().is_empty()),
        }
    }

    #[test]
    fn an_interface_name_says_what_kind_of_link_it_is() {
        assert_eq!(link_from_name("wlp3s0"), Link::WiFi);
        assert_eq!(link_from_name("wlan0"), Link::WiFi);
        assert_eq!(link_from_name("enp0s31f6"), Link::Ethernet);
        assert_eq!(link_from_name("eth0"), Link::Ethernet);
        assert_eq!(link_from_name("wwan0"), Link::Cellular);
        assert_eq!(link_from_name("pdp_ip0"), Link::Cellular);
        assert_eq!(link_from_name("tun0"), Link::Other);
        assert_eq!(link_from_name(""), Link::Unknown);
    }

    #[test]
    fn only_a_known_cellular_link_is_metered() {
        assert!(Link::Cellular.metered());
        assert!(!Link::WiFi.metered());
        assert!(!Link::Unknown.metered(), "unknown must not be charged for");
    }

    #[test]
    fn local_is_connected_but_not_online() {
        assert!(Reach::Local.connected());
        assert!(Reach::Online.connected());
        assert!(!Reach::Offline.connected());
    }

    #[test]
    fn this_machine_answers_or_refuses_by_name() {
        match network() {
            Ok(state) => {
                // Hors ligne avec un lien connu est possible (câble
                // branché, pas de route) ; en ligne sans lien connu ne
                // l'est pas sous Windows, mais l'est sous Linux faute de
                // lecture — on n'épingle donc que la cohérence du couple.
                if state.reach == Reach::Offline {
                    assert!(!state.reach.connected());
                }
            }
            Err(refused) => assert!(!refused.to_string().is_empty()),
        }
    }
}

//! Le réseau, sous Windows : le Network List Manager, et le type des
//! cartes.
//!
//! `INetworkListManager::GetConnectivity` est ce que Windows consulte
//! pour sa propre icône de réseau, globe barré compris : il distingue
//! « branché » de « l'Internet répond », ce qu'aucune lecture de carte
//! ne peut faire.
//!
//! Le genre de lien vient de `GetAdaptersAddresses` : le `IfType` de
//! la première carte active et non virtuelle. « Première » est une
//! approximation assumée — une machine avec un câble *et* du Wi-Fi a
//! deux liens, et cette fonction en rend un.

use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses,
    IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL,
    IF_TYPE_WWANPP, IF_TYPE_WWANPP2, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::NetworkListManager::{
    INetworkListManager, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV4_LOCALNETWORK,
    NLM_CONNECTIVITY_IPV6_INTERNET, NLM_CONNECTIVITY_IPV6_LOCALNETWORK, NetworkListManager,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};

use crate::error::OsError;
use crate::net::{Interface, Link, Network, Reach, WiFi, channel_of};

/// Ce que les drapeaux de `NLM_CONNECTIVITY` disent, en clair.
///
/// L'Internet par l'une des deux familles d'adresses suffit : une
/// machine en IPv6 seulement est en ligne.
pub(crate) fn reach_from(flags: i32) -> Reach {
    let internet = NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0;
    let local = NLM_CONNECTIVITY_IPV4_LOCALNETWORK.0 | NLM_CONNECTIVITY_IPV6_LOCALNETWORK.0;
    if flags & internet != 0 {
        Reach::Online
    } else if flags & local != 0 {
        Reach::Local
    } else {
        Reach::Offline
    }
}

/// Le genre de lien d'un `IfType` de l'IANA.
pub(crate) fn link_from_type(kind: u32) -> Option<Link> {
    Some(match kind {
        IF_TYPE_IEEE80211 => Link::WiFi,
        IF_TYPE_ETHERNET_CSMACD => Link::Ethernet,
        IF_TYPE_WWANPP | IF_TYPE_WWANPP2 => Link::Cellular,
        // Ni une boucle locale ni un tunnel ne sont le lien par lequel
        // on sort : une machine derrière un VPN a aussi la carte qui le
        // porte, et c'est elle qui compte.
        IF_TYPE_SOFTWARE_LOOPBACK | IF_TYPE_TUNNEL => return None,
        _ => Link::Other,
    })
}

fn reach() -> Result<Reach, OsError> {
    // SAFETY: COM pour ce fil ; déjà initialisé, l'appel le dit et c'est
    // sans conséquence.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // SAFETY: la classe documentée du Network List Manager.
    let flags = unsafe {
        let manager: INetworkListManager =
            CoCreateInstance(&NetworkListManager, None, CLSCTX_INPROC_SERVER).map_err(|error| {
                OsError::Platform(format!("the Network List Manager refused: {error}"))
            })?;
        manager.GetConnectivity().map_err(|error| {
            OsError::Platform(format!("the Network List Manager refused: {error}"))
        })?
    };
    Ok(reach_from(flags.0))
}

fn link() -> Link {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 0u32;
    // Un premier appel pour la taille : la liste est une chaîne de
    // structures de longueur variable, et c'est Windows qui la mesure.
    // SAFETY: aucun tampon, et la taille demandée en retour.
    let _ = unsafe { GetAdaptersAddresses(0, flags, None, None, &mut size) };
    if size == 0 {
        return Link::Unknown;
    }
    let mut buffer = vec![0u8; size as usize];
    // SAFETY: un tampon de la taille que Windows vient de dire, aligné
    // comme la structure l'exige puisqu'il vient d'un `Vec<u8>` dont on
    // ne lit que ce que Windows y écrit.
    let written = unsafe {
        GetAdaptersAddresses(
            0,
            flags,
            None,
            Some(buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
            &mut size,
        )
    };
    if written != 0 {
        return Link::Unknown;
    }
    let mut at = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !at.is_null() {
        // SAFETY: `at` est une entrée de la chaîne que Windows a écrite
        // dans ce tampon, et `Next` est son chaînage.
        let adapter = unsafe { &*at };
        if adapter.OperStatus == IfOperStatusUp
            && let Some(link) = link_from_type(adapter.IfType)
        {
            return link;
        }
        at = adapter.Next;
    }
    Link::Unknown
}

/// Un `SOCKADDR` de Windows en adresse IP.
///
/// # Safety
/// `at` est nul ou pointe un `SOCKADDR_IN`/`SOCKADDR_IN6` valide.
unsafe fn ip_of(
    at: *const windows::Win32::Networking::WinSock::SOCKADDR,
) -> Option<std::net::IpAddr> {
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_IN, SOCKADDR_IN6};
    if at.is_null() {
        return None;
    }
    // SAFETY: voir la fonction.
    unsafe {
        match (*at).sa_family {
            AF_INET => {
                let a = &*(at as *const SOCKADDR_IN);
                Some(std::net::Ipv4Addr::from(u32::from_be(a.sin_addr.S_un.S_addr)).into())
            }
            AF_INET6 => {
                let a = &*(at as *const SOCKADDR_IN6);
                Some(std::net::Ipv6Addr::from(a.sin6_addr.u.Byte).into())
            }
            _ => None,
        }
    }
}

/// `aa:bb:cc:dd:ee:ff`.
pub(crate) fn hex_mac(bytes: &[u8]) -> Option<String> {
    (!bytes.is_empty() && bytes.iter().any(|b| *b != 0)).then(|| {
        bytes
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(":")
    })
}

/// Ce que dit `dot11AuthAlgorithm`, comme Windows l'écrit dans ses réglages.
pub(crate) fn security_name(algorithm: i32, enabled: bool) -> String {
    use windows::Win32::NetworkManagement::WiFi::*;
    if !enabled {
        return "open".to_string();
    }
    match algorithm {
        a if a == DOT11_AUTH_ALGO_RSNA_PSK.0 => "WPA2",
        a if a == DOT11_AUTH_ALGO_RSNA.0 => "WPA2-Enterprise",
        a if a == DOT11_AUTH_ALGO_WPA_PSK.0 => "WPA",
        a if a == DOT11_AUTH_ALGO_WPA.0 => "WPA-Enterprise",
        a if a == DOT11_AUTH_ALGO_WPA3_SAE.0 => "WPA3",
        a if a == DOT11_AUTH_ALGO_WPA3_ENT.0 || a == DOT11_AUTH_ALGO_WPA3_ENT_192.0 => {
            "WPA3-Enterprise"
        }
        a if a == DOT11_AUTH_ALGO_OWE.0 => "OWE",
        a if a == DOT11_AUTH_ALGO_80211_SHARED_KEY.0 => "WEP",
        _ => "secured",
    }
    .to_string()
}

/// Le Wi-Fi de chaque carte associée, par le GUID de la carte (`{…}`, en
/// majuscules), lu par la WLAN API.
fn wlan() -> std::collections::HashMap<String, WiFi> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::WiFi::*;
    let mut out = std::collections::HashMap::new();
    let mut version = 0u32;
    let mut handle = HANDLE::default();
    // SAFETY: la poignée est fermée en fin de fonction ; chaque mémoire
    // rendue par la WLAN API lui est rendue par `WlanFreeMemory`.
    unsafe {
        if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
            return out;
        }
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, None, &mut list) == 0 && !list.is_null() {
            let count = (*list).dwNumberOfItems as usize;
            let infos = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), count);
            for info in infos {
                if info.isState != wlan_interface_state_connected {
                    continue;
                }
                let mut size = 0u32;
                let mut data: *mut std::ffi::c_void = std::ptr::null_mut();
                if WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut size,
                    &mut data,
                    None,
                ) != 0
                    || data.is_null()
                {
                    continue;
                }
                let attributes = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
                let association = &attributes.wlanAssociationAttributes;
                let ssid = association.dot11Ssid;
                let name =
                    String::from_utf8_lossy(&ssid.ucSSID[..(ssid.uSSIDLength as usize).min(32)])
                        .into_owned();
                let bssid = association.dot11Bssid;
                let mut wifi = WiFi {
                    ssid: (!name.is_empty()).then_some(name),
                    bssid: hex_mac(&bssid),
                    quality: Some(association.wlanSignalQuality.min(100) as u8),
                    rate_mbps: Some(association.ulTxRate / 1000),
                    security: Some(security_name(
                        attributes.wlanSecurityAttributes.dot11AuthAlgorithm.0,
                        attributes.wlanSecurityAttributes.bSecurityEnabled.as_bool(),
                    )),
                    ..Default::default()
                };
                // The frequency and the power, from the access point's own entry.
                let mut bss: *mut WLAN_BSS_LIST = std::ptr::null_mut();
                if WlanGetNetworkBssList(
                    handle,
                    &info.InterfaceGuid,
                    Some(&ssid),
                    dot11_BSS_type_infrastructure,
                    attributes.wlanSecurityAttributes.bSecurityEnabled.as_bool(),
                    None,
                    &mut bss,
                ) == 0
                    && !bss.is_null()
                {
                    let n = (*bss).dwNumberOfItems as usize;
                    let entries = std::slice::from_raw_parts((*bss).wlanBssEntries.as_ptr(), n);
                    if let Some(entry) = entries.iter().find(|e| e.dot11Bssid == bssid) {
                        let mhz = entry.ulChCenterFrequency / 1000;
                        wifi.frequency_mhz = Some(mhz);
                        wifi.channel = channel_of(mhz);
                        wifi.signal_dbm = Some(entry.lRssi);
                    }
                    WlanFreeMemory(bss.cast());
                }
                WlanFreeMemory(data);
                let g = info.InterfaceGuid;
                out.insert(
                    format!(
                        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
                        g.data1, g.data2, g.data3, g.data4[0], g.data4[1], g.data4[2], g.data4[3],
                        g.data4[4], g.data4[5], g.data4[6], g.data4[7]
                    ),
                    wifi,
                );
            }
            WlanFreeMemory(list.cast());
        }
        WlanCloseHandle(handle, None);
    }
    out
}

pub fn interfaces() -> Result<Vec<Interface>, OsError> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GetIfEntry2, MIB_IF_ROW2,
    };
    let flags = GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER
        | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut size = 0u32;
    // SAFETY: comme dans `link` : la taille d'abord, puis la liste.
    let _ = unsafe { GetAdaptersAddresses(0, flags, None, None, &mut size) };
    if size == 0 {
        return Ok(Vec::new());
    }
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: `buffer` holds at least `size` bytes, aligned for the structure, and outlives the call.
    let written = unsafe {
        GetAdaptersAddresses(
            0,
            flags,
            None,
            Some(buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
            &mut size,
        )
    };
    if written != 0 {
        return Err(OsError::Platform(format!(
            "GetAdaptersAddresses refused ({written})"
        )));
    }
    let wifi = wlan();
    let mut out = Vec::new();
    let mut best_metric = u32::MAX;
    let mut at = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !at.is_null() {
        // SAFETY: une entrée de la chaîne que Windows vient d'écrire.
        let adapter = unsafe { &*at };
        at = adapter.Next;
        if adapter.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        // SAFETY: des chaînes et des listes de la même entrée.
        let (name, description, guid) = unsafe {
            (
                adapter.FriendlyName.to_string().unwrap_or_default(),
                adapter.Description.to_string().unwrap_or_default(),
                adapter
                    .AdapterName
                    .to_string()
                    .unwrap_or_default()
                    .to_uppercase(),
            )
        };
        let (mut ipv4, mut ipv6) = (Vec::new(), Vec::new());
        let mut unicast = adapter.FirstUnicastAddress;
        while !unicast.is_null() {
            // SAFETY: la liste chaînée de cette entrée.
            let u = unsafe { &*unicast };
            // SAFETY: `lpSockaddr` comes from the same list Windows wrote, and stays valid while `buffer` lives.
            match unsafe { ip_of(u.Address.lpSockaddr) } {
                Some(std::net::IpAddr::V4(a)) => ipv4.push(a),
                Some(std::net::IpAddr::V6(a)) => ipv6.push(a),
                None => {}
            }
            unicast = u.Next;
        }
        let gateway = if adapter.FirstGatewayAddress.is_null() {
            None
        } else {
            // SAFETY: la première passerelle de cette entrée.
            unsafe { ip_of((*adapter.FirstGatewayAddress).Address.lpSockaddr) }
        };
        let mut row = MIB_IF_ROW2 {
            InterfaceLuid: adapter.Luid,
            ..Default::default()
        };
        // SAFETY: une ligne dont seul le LUID est rempli, comme demandé.
        let counted = unsafe { GetIfEntry2(&mut row) }.is_ok();
        let up = adapter.OperStatus == IfOperStatusUp;
        if up && gateway.is_some() && adapter.Ipv4Metric < best_metric {
            best_metric = adapter.Ipv4Metric;
        }
        let speed = adapter.TransmitLinkSpeed;
        out.push((
            adapter.Ipv4Metric,
            Interface {
                link: link_from_type(adapter.IfType).unwrap_or(Link::Other),
                up,
                default_route: false,
                mac: hex_mac(
                    &adapter.PhysicalAddress[..(adapter.PhysicalAddressLength as usize).min(8)],
                ),
                ipv4,
                ipv6,
                gateway,
                mtu: Some(adapter.Mtu).filter(|m| *m != u32::MAX),
                speed_mbps: Some(speed / 1_000_000).filter(|s| *s > 0 && speed != u64::MAX),
                received_bytes: counted.then_some(row.InOctets),
                sent_bytes: counted.then_some(row.OutOctets),
                wifi: wifi.get(&guid).cloned(),
                name,
                description,
            },
        ));
    }
    let mut cards: Vec<Interface> = out
        .into_iter()
        .map(|(metric, mut card)| {
            card.default_route = card.up && card.gateway.is_some() && metric == best_metric;
            card
        })
        .collect();
    cards.sort_by(|a, b| {
        b.default_route
            .cmp(&a.default_route)
            .then(a.name.cmp(&b.name))
    });
    Ok(cards)
}

pub fn network() -> Result<Network, OsError> {
    Ok(Network {
        reach: reach()?,
        link: link(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_and_a_security_are_written_as_windows_shows_them() {
        assert_eq!(
            hex_mac(&[0xb8, 0xee, 0x65, 0x41, 0x2f, 0x05]).as_deref(),
            Some("b8:ee:65:41:2f:05")
        );
        assert_eq!(hex_mac(&[0; 6]), None);
        assert_eq!(hex_mac(&[]), None);
        use windows::Win32::NetworkManagement::WiFi::*;
        assert_eq!(security_name(DOT11_AUTH_ALGO_RSNA_PSK.0, true), "WPA2");
        assert_eq!(security_name(DOT11_AUTH_ALGO_WPA3_SAE.0, true), "WPA3");
        assert_eq!(security_name(DOT11_AUTH_ALGO_80211_OPEN.0, false), "open");
    }

    #[test]
    fn the_internet_wins_over_the_local_network() {
        let both = NLM_CONNECTIVITY_IPV4_LOCALNETWORK.0 | NLM_CONNECTIVITY_IPV4_INTERNET.0;
        assert_eq!(reach_from(both), Reach::Online);
        assert_eq!(reach_from(NLM_CONNECTIVITY_IPV6_INTERNET.0), Reach::Online);
        assert_eq!(
            reach_from(NLM_CONNECTIVITY_IPV4_LOCALNETWORK.0),
            Reach::Local
        );
        assert_eq!(reach_from(0), Reach::Offline);
    }

    #[test]
    fn a_loopback_or_a_tunnel_is_not_the_link_we_go_out_by() {
        assert_eq!(link_from_type(IF_TYPE_SOFTWARE_LOOPBACK), None);
        assert_eq!(link_from_type(IF_TYPE_TUNNEL), None);
        assert_eq!(link_from_type(IF_TYPE_IEEE80211), Some(Link::WiFi));
        assert_eq!(
            link_from_type(IF_TYPE_ETHERNET_CSMACD),
            Some(Link::Ethernet)
        );
        assert_eq!(link_from_type(IF_TYPE_WWANPP), Some(Link::Cellular));
        assert_eq!(link_from_type(999), Some(Link::Other));
    }
}

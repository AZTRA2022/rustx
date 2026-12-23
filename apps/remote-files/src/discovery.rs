//! La découverte des machines du réseau local, par UDP.
//!
//! # Wi-Fi 2,4 GHz, 5 GHz, Ethernet : un seul réseau
//!
//! La bande radio (2,4 ou 5 GHz) et le câble ne sont que la couche
//! physique. Une box ou un point d'accès pont tous ces liens dans le même
//! réseau IP : un portable en 5 GHz, une tour en Ethernet et un vieux
//! portable en 2,4 GHz ont des adresses du même sous-réseau
//! (192.168.1.0/24 par exemple) et se voient par diffusion. Rien ici ne
//! dépend donc de la bande : on parle à chaque *interface IPv4* active, quelle
//! qu'elle soit. (Seul un « réseau invité » ou une isolation des clients
//! activée sur le point d'accès sépare les machines ; aucun logiciel n'y peut
//! rien.)
//!
//! # Comment une machine apparaît
//!
//! - Toutes les deux secondes, chaque copie dit `RXF2 HERE <port> <id> <nom>`
//!   sur chaque interface : à l'adresse de diffusion dirigée de son
//!   sous-réseau (RFC 919 / RFC 922 : l'adresse avec tous les bits d'hôte à
//!   1), à 255.255.255.255, et au groupe multicast [`GROUP`] (RFC 1112,
//!   portée locale 239.0.0.0/8 de la RFC 2365).
//! - Au démarrage, et chaque fois que les adresses de la machine changent
//!   (Wi-Fi rebranché, nouveau bail DHCP), elle demande `RXF2 WHO …` : chaque
//!   copie qui l'entend répond aussitôt `HERE` directement à l'expéditeur. Une
//!   machine apparaît ainsi en bien moins d'une seconde, sans attendre le
//!   prochain tour.
//! - Une machine qui ne s'est pas fait entendre depuis [`OFFLINE_AFTER`]
//!   passe « hors ligne » ; elle est oubliée après [`FORGET_AFTER`].
//!
//! # Deux prises
//!
//! L'une écoute sur le port de découverte, avec `SO_REUSEADDR` (et
//! `SO_REUSEPORT` sous Unix) pour que plusieurs copies sur la même machine
//! entendent toutes les diffusions. L'autre, sur un port éphémère, envoie et
//! reçoit les réponses directes : sous Linux, un datagramme direct vers un
//! port partagé n'arrive qu'à une seule des prises, alors qu'un port
//! éphémère n'est qu'à soi. Si le port de découverte est tenu par une copie
//! qui ne le partage pas, on réessaie toutes les cinq secondes ; en
//! attendant, les réponses aux `WHO` arrivent quand même.
//!
//! L'ancien format `RXF1 <port> <nom>` est encore lu, et dit, pour les
//! copies d'avant.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

/// Le port où les annonces arrivent.
pub const DISCOVERY_PORT: u16 = 7879;
/// Le groupe multicast des annonces, de portée locale (RFC 2365).
pub const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 78, 79);
/// Entre deux annonces.
pub const EVERY: Duration = Duration::from_secs(2);
/// Sans nouvelles depuis ce temps, une machine est hors ligne.
pub const OFFLINE_AFTER: Duration = Duration::from_secs(7);
/// Sans nouvelles depuis ce temps, elle est oubliée.
pub const FORGET_AFTER: Duration = Duration::from_secs(300);

/// Ce qu'une annonce dit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// « Je suis là. »
    Here,
    /// « Qui est là ? » — vaut aussi « je suis là ».
    Who,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Announce {
    pub kind: Kind,
    /// Le port HTTP de la copie qui parle.
    pub port: u16,
    /// L'identifiant de la copie, tiré au démarrage ; vide pour `RXF1`.
    pub id: String,
    pub name: String,
}

/// Un nom lisible et court : ni caractère de contrôle, ni plus de 64 signes.
fn clean(name: &str) -> String {
    let kept: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
    kept.trim().to_string()
}

/// Lire un datagramme ; `None` s'il n'est pas à nous ou mal formé.
pub fn parse(text: &str) -> Option<Announce> {
    let text = text.trim_end_matches(['\n', '\r', '\0']);
    if let Some(rest) = text.strip_prefix("RXF1 ") {
        let (port, name) = rest.split_once(' ').unwrap_or((rest, ""));
        let port = port.parse().ok().filter(|p| *p != 0)?;
        return Some(Announce {
            kind: Kind::Here,
            port,
            id: String::new(),
            name: clean(name),
        });
    }
    let mut parts = text.strip_prefix("RXF2 ")?.splitn(4, ' ');
    let kind = match parts.next()? {
        "HERE" => Kind::Here,
        "WHO" => Kind::Who,
        _ => return None,
    };
    let port = parts.next()?.parse().ok().filter(|p| *p != 0)?;
    let id = parts.next()?;
    if id.is_empty() || id.len() > 32 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(Announce {
        kind,
        port,
        id: id.to_string(),
        name: clean(parts.next().unwrap_or("")),
    })
}

/// L'inverse de [`parse`].
pub fn format(a: &Announce) -> String {
    let kind = if a.kind == Kind::Who { "WHO" } else { "HERE" };
    format!("RXF2 {kind} {} {} {}", a.port, a.id, clean(&a.name))
}

// ---- qui a été entendu ---------------------------------------------------

/// Une machine du réseau, telle que la page la montre.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Peer {
    pub id: String,
    pub name: String,
    /// `ip:port`, ce qu'on tape pour la joindre.
    pub addr: String,
    pub online: bool,
    /// Depuis combien de secondes elle s'est tue.
    pub quiet: u64,
}

#[derive(Clone, Debug)]
struct Seen {
    id: String,
    name: String,
    ip: IpAddr,
    port: u16,
    /// Quand cette adresse-là a été entendue pour la dernière fois.
    ip_at: Duration,
    at: Duration,
}

/// Les machines entendues. Le temps est donné par l'appelant (depuis un
/// point quelconque), pour que les tests n'attendent pas.
#[derive(Default, Debug)]
pub struct Peers {
    seen: Vec<Seen>,
}

impl Peers {
    /// Noter une annonce venue de `ip` ; vrai si la machine est nouvelle ou
    /// revient après avoir été hors ligne.
    pub fn hear(&mut self, a: &Announce, ip: IpAddr, now: Duration) -> bool {
        // Une copie d'avant n'a pas d'identifiant : son adresse en tient lieu,
        // et elle s'efface devant une copie nouvelle à la même adresse.
        let id = if a.id.is_empty() {
            format!("{ip}:{}", a.port)
        } else {
            a.id.clone()
        };
        if a.id.is_empty()
            && self
                .seen
                .iter()
                .any(|s| s.ip == ip && s.port == a.port && s.id != id)
        {
            return false;
        }
        if !a.id.is_empty() {
            let legacy = format!("{ip}:{}", a.port);
            self.seen.retain(|s| s.id != legacy);
        }
        match self.seen.iter_mut().find(|s| s.id == id) {
            Some(s) => {
                let back = now.saturating_sub(s.at) > OFFLINE_AFTER;
                // Une machine branchée deux fois (Wi-Fi et câble) est entendue
                // par deux adresses : on garde celle qu'on a, tant qu'elle parle.
                if s.ip == ip || now.saturating_sub(s.ip_at) > OFFLINE_AFTER {
                    s.ip = ip;
                    s.ip_at = now;
                }
                s.port = a.port;
                if !a.name.is_empty() {
                    s.name = a.name.clone();
                }
                s.at = now;
                back
            }
            None => {
                self.seen.push(Seen {
                    id,
                    name: a.name.clone(),
                    ip,
                    port: a.port,
                    ip_at: now,
                    at: now,
                });
                true
            }
        }
    }

    /// Toutes, les muettes depuis trop longtemps oubliées.
    pub fn list(&mut self, now: Duration) -> Vec<Peer> {
        self.seen
            .retain(|s| now.saturating_sub(s.at) <= FORGET_AFTER);
        let mut out: Vec<Peer> = self
            .seen
            .iter()
            .map(|s| {
                let quiet = now.saturating_sub(s.at);
                let name = if s.name.is_empty() {
                    s.ip.to_string()
                } else {
                    s.name.clone()
                };
                Peer {
                    id: s.id.clone(),
                    name,
                    addr: SocketAddr::new(s.ip, s.port).to_string(),
                    online: quiet <= OFFLINE_AFTER,
                    quiet: quiet.as_secs(),
                }
            })
            .collect();
        out.sort_by(|a, b| {
            b.online
                .cmp(&a.online)
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        out
    }
}

// ---- les interfaces ----------------------------------------------------------

/// Une interface IPv4 active : son adresse et l'adresse de diffusion de son
/// sous-réseau.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Iface {
    pub ip: Ipv4Addr,
    pub broadcast: Ipv4Addr,
}

/// L'adresse de diffusion dirigée : les bits d'hôte à 1 (RFC 919, RFC 922).
#[cfg_attr(windows, allow(dead_code))]
pub fn broadcast_of(ip: Ipv4Addr, mask: Ipv4Addr) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(ip) | !u32::from(mask))
}

/// Les interfaces IPv4 montées, la boucle locale exceptée.
#[cfg(unix)]
pub fn interfaces() -> Vec<Iface> {
    let mut out = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` remplit une liste chaînée qu'on lit sans la
    // garder, puis qu'on rend par `freeifaddrs`.
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return out;
        }
        let mut at = list;
        while !at.is_null() {
            let i = &*at;
            at = i.ifa_next;
            let flags = i.ifa_flags as libc::c_int;
            if flags & libc::IFF_UP == 0
                || flags & libc::IFF_LOOPBACK != 0
                || i.ifa_addr.is_null()
                || i32::from((*i.ifa_addr).sa_family) != libc::AF_INET
            {
                continue;
            }
            let ip = Ipv4Addr::from(u32::from_be(
                (*(i.ifa_addr as *const libc::sockaddr_in)).sin_addr.s_addr,
            ));
            let mask = if i.ifa_netmask.is_null() {
                Ipv4Addr::new(255, 255, 255, 0)
            } else {
                Ipv4Addr::from(u32::from_be(
                    (*(i.ifa_netmask as *const libc::sockaddr_in))
                        .sin_addr
                        .s_addr,
                ))
            };
            // Un lien point à point (VPN) n'a pas de sous-réseau à qui parler.
            let broadcast = if flags & libc::IFF_BROADCAST != 0 {
                broadcast_of(ip, mask)
            } else {
                continue;
            };
            out.push(Iface { ip, broadcast });
        }
        libc::freeifaddrs(list);
    }
    out.sort();
    out.dedup();
    out
}

/// Ailleurs : l'interface de la route par défaut ; la diffusion limitée
/// (255.255.255.255) et le multicast couvrent ce que l'on ne connaît pas.
#[cfg(not(unix))]
pub fn interfaces() -> Vec<Iface> {
    let Some(ip) = (|| {
        let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
        socket.connect(("192.0.2.1", 9)).ok()?;
        match socket.local_addr().ok()?.ip() {
            IpAddr::V4(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
            _ => None,
        }
    })() else {
        return Vec::new();
    };
    vec![Iface {
        ip,
        broadcast: Ipv4Addr::BROADCAST,
    }]
}

// ---- la découverte qui tourne ---------------------------------------------------

/// Ce qu'une découverte écoute et où elle parle.
#[derive(Clone)]
pub struct Config {
    /// Le port HTTP annoncé.
    pub http_port: u16,
    /// Le port des annonces ([`DISCOVERY_PORT`], un autre dans les tests).
    pub listen: u16,
    pub group: Ipv4Addr,
    /// Le nom à annoncer, lu à chaque annonce.
    pub name: Arc<dyn Fn() -> String + Send + Sync>,
    /// Des adresses de plus où parler (des tests sur 127.0.0.1).
    pub extra: Vec<SocketAddr>,
}

/// Une découverte en marche.
pub struct Discovery {
    pub id: String,
    cfg: Config,
    start: Instant,
    peers: Mutex<Peers>,
    talk: UdpSocket,
    /// Dernière réponse directe donnée, par machine : on ne répond pas deux
    /// fois dans la même demi-seconde.
    answered: Mutex<Vec<(String, Duration)>>,
}

/// Un identifiant tiré au hasard : `RandomState` est semé par le système.
fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    h.write_u32(std::process::id());
    format!("{:016x}", h.finish())
}

/// La prise du port de découverte, partagée avec les autres copies.
fn listener(port: u16) -> std::io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    socket.set_reuse_port(true)?;
    socket.bind(&SocketAddr::from(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).into())?;
    Ok(socket.into())
}

impl Discovery {
    pub fn start(cfg: Config) -> std::io::Result<Arc<Discovery>> {
        let talk = UdpSocket::bind(("0.0.0.0", 0))?;
        talk.set_broadcast(true)?;
        let _ = talk.set_multicast_ttl_v4(1);
        let _ = talk.set_multicast_loop_v4(true);
        let me = Arc::new(Discovery {
            id: new_id(),
            cfg,
            start: Instant::now(),
            peers: Mutex::new(Peers::default()),
            talk,
            answered: Mutex::new(Vec::new()),
        });
        // Les réponses directes arrivent sur la prise qui parle.
        let d = me.clone();
        let socket = me.talk.try_clone()?;
        std::thread::spawn(move || d.receive(&socket));
        // Les diffusions, sur le port partagé, dès qu'on l'obtient.
        let d = me.clone();
        std::thread::spawn(move || {
            loop {
                match listener(d.cfg.listen) {
                    Ok(socket) => {
                        let mut joined = Vec::new();
                        d.join(&socket, &mut joined);
                        let reader = socket.try_clone();
                        let d2 = d.clone();
                        if let Ok(reader) = reader {
                            std::thread::spawn(move || d2.receive(&reader));
                        }
                        // Rejoindre le groupe sur les interfaces qui arrivent.
                        loop {
                            std::thread::sleep(EVERY);
                            d.join(&socket, &mut joined);
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_secs(5)),
                }
            }
        });
        // Les annonces ; une demande au départ et à chaque changement d'adresse.
        let d = me.clone();
        std::thread::spawn(move || {
            let mut known: Vec<Iface> = Vec::new();
            let mut first = true;
            loop {
                let now = interfaces();
                let changed = now != known;
                known = now;
                if first || changed {
                    d.say(Kind::Who, &known);
                    first = false;
                } else {
                    d.say(Kind::Here, &known);
                }
                // Regarder les interfaces plus souvent qu'on ne parle : un
                // changement d'adresse se voit en une demi-seconde.
                let until = Instant::now() + EVERY;
                while Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(500));
                    if interfaces() != known {
                        break;
                    }
                }
            }
        });
        Ok(me)
    }

    fn join(&self, socket: &UdpSocket, joined: &mut Vec<Ipv4Addr>) {
        for i in interfaces() {
            if !joined.contains(&i.ip) && socket.join_multicast_v4(&self.cfg.group, &i.ip).is_ok() {
                joined.push(i.ip);
            }
        }
        if joined.is_empty()
            && socket
                .join_multicast_v4(&self.cfg.group, &Ipv4Addr::UNSPECIFIED)
                .is_ok()
        {
            joined.push(Ipv4Addr::UNSPECIFIED);
        }
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn me(&self, kind: Kind) -> Announce {
        Announce {
            kind,
            port: self.cfg.http_port,
            id: self.id.clone(),
            name: (self.cfg.name)(),
        }
    }

    /// Parler à tout le réseau : chaque sous-réseau, la diffusion limitée, le
    /// groupe sur chaque interface, plus les adresses données.
    fn say(&self, kind: Kind, ifaces: &[Iface]) {
        let text = format(&self.me(kind));
        let port = self.cfg.listen;
        let mut to: Vec<SocketAddr> = ifaces
            .iter()
            .map(|i| SocketAddr::from((i.broadcast, port)))
            .collect();
        to.push(SocketAddr::from((Ipv4Addr::BROADCAST, port)));
        to.extend(self.cfg.extra.iter().copied());
        to.dedup();
        for addr in &to {
            let _ = self.talk.send_to(text.as_bytes(), addr);
        }
        if let Ok(s) = self.talk.try_clone().map(Socket::from) {
            for i in ifaces {
                if s.set_multicast_if_v4(&i.ip).is_ok() {
                    let _ = self.talk.send_to(text.as_bytes(), (self.cfg.group, port));
                }
            }
            if ifaces.is_empty() {
                let _ = self.talk.send_to(text.as_bytes(), (self.cfg.group, port));
            }
        }
        // Les copies d'avant ne lisent que `RXF1`.
        if kind == Kind::Here && port == DISCOVERY_PORT {
            let old = format!("RXF1 {} {}", self.cfg.http_port, clean(&(self.cfg.name)()));
            let _ = self
                .talk
                .send_to(old.as_bytes(), (Ipv4Addr::BROADCAST, port));
        }
    }

    fn receive(&self, socket: &UdpSocket) {
        let mut buf = [0u8; 512];
        while let Ok((n, from)) = socket.recv_from(&mut buf) {
            let Some(a) = parse(&String::from_utf8_lossy(&buf[..n])) else {
                continue;
            };
            if a.id == self.id {
                continue;
            }
            let now = self.now();
            self.peers.lock().unwrap().hear(&a, from.ip(), now);
            if a.kind == Kind::Who {
                let mut answered = self.answered.lock().unwrap();
                answered.retain(|(_, at)| now.saturating_sub(*at) < Duration::from_millis(500));
                if !answered.iter().any(|(id, _)| *id == a.id) {
                    answered.push((a.id.clone(), now));
                    let _ = self
                        .talk
                        .send_to(format(&self.me(Kind::Here)).as_bytes(), from);
                }
            }
        }
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.peers.lock().unwrap().list(self.now())
    }
}

/// La découverte de l'application, une par processus.
static RUNNING: OnceLock<Arc<Discovery>> = OnceLock::new();

pub fn run(http_port: u16, name: Arc<dyn Fn() -> String + Send + Sync>) {
    if let Ok(d) = Discovery::start(Config {
        http_port,
        listen: DISCOVERY_PORT,
        group: GROUP,
        name,
        extra: Vec::new(),
    }) {
        let _ = RUNNING.set(d);
    }
}

pub fn peers() -> Vec<Peer> {
    RUNNING.get().map(|d| d.peers()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announces_are_read_and_written_back() {
        let a = Announce {
            kind: Kind::Who,
            port: 7878,
            id: "a1b2c3".into(),
            name: "Bureau de Sam".into(),
        };
        assert_eq!(parse(&format(&a)), Some(a.clone()));
        assert_eq!(
            parse("RXF2 HERE 7880 ff00 PC  avec espaces\n").map(|a| (a.kind, a.port, a.name)),
            Some((Kind::Here, 7880, "PC  avec espaces".to_string()))
        );
        // L'ancien format.
        assert_eq!(
            parse("RXF1 7878 vieux pc"),
            Some(Announce {
                kind: Kind::Here,
                port: 7878,
                id: String::new(),
                name: "vieux pc".into()
            })
        );
        // Ce qui n'est pas à nous, ou mal formé.
        for bad in [
            "",
            "HELLO",
            "RXF2 HERE",
            "RXF2 HERE 0 abc x",
            "RXF2 HERE 99999 abc x",
            "RXF2 MAYBE 7878 abc x",
            "RXF2 HERE 7878 a/b x",
            "RXF1 port nom",
            "RXF2 HERE 7878  x",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
        // Un nom ne porte ni retour à la ligne ni longueur sans fin.
        let long = parse(&format!("RXF2 HERE 1 id {}\u{7}", "x".repeat(200))).unwrap();
        assert_eq!(long.name.len(), 64);
    }

    #[test]
    fn a_subnet_broadcasts_on_its_host_bits() {
        assert_eq!(
            broadcast_of(
                Ipv4Addr::new(192, 168, 1, 20),
                Ipv4Addr::new(255, 255, 255, 0)
            ),
            Ipv4Addr::new(192, 168, 1, 255)
        );
        assert_eq!(
            broadcast_of(Ipv4Addr::new(10, 1, 2, 3), Ipv4Addr::new(255, 255, 0, 0)),
            Ipv4Addr::new(10, 1, 255, 255)
        );
        assert_eq!(
            broadcast_of(
                Ipv4Addr::new(172, 16, 5, 9),
                Ipv4Addr::new(255, 255, 252, 0)
            ),
            Ipv4Addr::new(172, 16, 7, 255)
        );
    }

    #[test]
    fn a_machine_goes_offline_then_is_forgotten() {
        let mut peers = Peers::default();
        let ip = IpAddr::from([192, 168, 1, 9]);
        let here = Announce {
            kind: Kind::Here,
            port: 7878,
            id: "abc".into(),
            name: "tour".into(),
        };
        let s = Duration::from_secs;
        assert!(peers.hear(&here, ip, s(0)));
        assert!(!peers.hear(&here, ip, s(2)));
        assert_eq!(peers.list(s(3))[0].addr, "192.168.1.9:7878");
        assert!(peers.list(s(9))[0].online);
        let gone = peers.list(s(10));
        assert!(!gone[0].online && gone[0].quiet == 8);
        // Elle revient : c'est une nouvelle.
        assert!(peers.hear(&here, ip, s(20)));
        assert!(peers.list(s(20 + 301)).is_empty());
    }

    #[test]
    fn one_machine_heard_twice_is_one_machine() {
        let mut peers = Peers::default();
        let s = Duration::from_secs;
        let (wifi, cable) = (
            IpAddr::from([192, 168, 1, 9]),
            IpAddr::from([192, 168, 1, 10]),
        );
        let old = Announce {
            kind: Kind::Here,
            port: 7878,
            id: String::new(),
            name: "tour".into(),
        };
        let new = Announce {
            id: "abc".into(),
            ..old.clone()
        };
        peers.hear(&old, wifi, s(0));
        peers.hear(&new, wifi, s(0));
        peers.hear(&old, wifi, s(1));
        peers.hear(&new, cable, s(1));
        let all = peers.list(s(1));
        assert_eq!(all.len(), 1);
        // L'adresse qui parle encore est gardée ; l'autre prend le relais
        // quand la première se tait.
        assert_eq!(all[0].addr, "192.168.1.9:7878");
        peers.hear(&new, cable, s(9));
        assert_eq!(peers.list(s(9))[0].addr, "192.168.1.10:7878");
    }

    /// Deux découvertes sur 127.0.0.1 : la seconde voit la première dès sa
    /// demande, sans attendre une annonce.
    #[test]
    fn a_new_copy_sees_the_others_at_once() {
        let named = |n: &'static str| -> Arc<dyn Fn() -> String + Send + Sync> {
            Arc::new(move || n.to_string())
        };
        let (pa, pb) = (47_981, 47_982);
        let a = Discovery::start(Config {
            http_port: 1111,
            listen: pa,
            group: GROUP,
            name: named("A"),
            extra: vec![SocketAddr::from(([127, 0, 0, 1], pb))],
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let t = Instant::now();
        let b = Discovery::start(Config {
            http_port: 2222,
            listen: pb,
            group: GROUP,
            name: named("B"),
            extra: vec![SocketAddr::from(([127, 0, 0, 1], pa))],
        })
        .unwrap();
        while !b.peers().iter().any(|p| p.name == "A") {
            assert!(
                t.elapsed() < Duration::from_secs(1),
                "A pas vue en une seconde"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        eprintln!("A vue par B en {:?}", t.elapsed());
        let seen = b.peers().into_iter().find(|p| p.name == "A").unwrap();
        assert!(seen.online && seen.addr.ends_with(":1111") && seen.id == a.id);
        while !a.peers().iter().any(|p| p.name == "B") {
            assert!(
                t.elapsed() < Duration::from_secs(1),
                "B pas vue en une seconde"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(b.peers().iter().all(|p| p.id != b.id));
    }

    /// Par les vraies interfaces : deux copies partagent le même port
    /// (`SO_REUSEPORT`) et ne se parlent que par diffusion et multicast, que
    /// le noyau renvoie aussi à la machine elle-même. Sans interface (un
    /// conteneur sans réseau), rien à vérifier.
    #[test]
    fn two_copies_share_the_port_and_hear_each_other_on_the_lan() {
        if interfaces().is_empty() {
            eprintln!("aucune interface IPv4 : test passé");
            return;
        }
        let named = |n: &'static str| -> Arc<dyn Fn() -> String + Send + Sync> {
            Arc::new(move || n.to_string())
        };
        let port = 47_983;
        let a = Discovery::start(Config {
            http_port: 3333,
            listen: port,
            group: GROUP,
            name: named("LanA"),
            extra: Vec::new(),
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let t = Instant::now();
        let b = Discovery::start(Config {
            http_port: 4444,
            listen: port,
            group: GROUP,
            name: named("LanB"),
            extra: Vec::new(),
        })
        .unwrap();
        while !b.peers().iter().any(|p| p.id == a.id) || !a.peers().iter().any(|p| p.id == b.id) {
            assert!(
                t.elapsed() < Duration::from_secs(3),
                "pas entendues par le réseau local"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        eprintln!("entendues par le réseau local en {:?}", t.elapsed());
    }
}

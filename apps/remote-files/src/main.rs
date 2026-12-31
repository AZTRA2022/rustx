//! A remote file explorer between PCs. Each copy serves every file of its
//! machine on the local network, to the machines that have its code; the
//! window browses any paired machine, downloads from it and sends files to
//! one or several. A search reads an index of the disk kept in memory.
//!
//! The page is `app/page.rsx`; this file holds what it computes.

mod discovery;
mod icons;
mod index;
mod invite;
mod net;
mod store;

use std::sync::OnceLock;

pub use discovery::Peer;
pub use icons::{FOLDER, file_icon};
pub use net::{Done, Entry, Hello, Usage};
use rustx::{App, Config, ToValue};
pub use store::{Device, Me, Transfer};
pub use store::{
    load_activity, load_devices, load_me, load_tags, new_code, save_devices, save_me, save_tags,
};

/// The port this copy serves on, once it is listening.
static PORT: OnceLock<u16> = OnceLock::new();

pub fn port() -> u16 {
    PORT.get().copied().unwrap_or(0)
}

/// This machine first, as the explorer addresses it, then the paired ones.
pub fn machines(me: &Me, devices: &[Device]) -> Vec<Device> {
    let mut all = vec![Device {
        name: me.name.clone(),
        addr: format!("127.0.0.1:{}", port()),
        code: me.code.clone(),
        email: me.email.clone(),
    }];
    all.extend(devices.iter().cloned());
    all
}

/// Serve `me` as it is now.
pub fn share(me: &Me) {
    net::set_share(net::Share {
        root: me.root.clone().into(),
        code: me.code.clone(),
        name: me.name.clone(),
        email: me.email.clone(),
    });
}

// ---- jobs the page starts -------------------------------------------------

pub fn ask_list(d: &Device, path: &str) {
    let (addr, code, path) = (d.addr.clone(), d.code.clone(), path.to_string());
    net::spawn(move || Done::Listed {
        device: addr.clone(),
        entries: net::list_remote(&addr, &code, &path),
        path,
    });
}

pub fn ask_recent(d: &Device) {
    let (addr, code) = (d.addr.clone(), d.code.clone());
    net::spawn(move || Done::Recent {
        device: addr.clone(),
        entries: net::recent_remote(&addr, &code),
    });
}

pub fn ask_search(d: &Device, query: &str) {
    let (addr, code, query) = (d.addr.clone(), d.code.clone(), query.to_string());
    net::spawn(move || Done::Found {
        device: addr.clone(),
        entries: net::search_remote(&addr, &code, &query),
        query,
    });
}

pub fn ask_usage(d: &Device) {
    let (addr, code) = (d.addr.clone(), d.code.clone());
    net::spawn(move || Done::Used {
        device: addr.clone(),
        usage: net::usage_remote(&addr, &code),
    });
}

pub fn ask_hello(addr: &str) {
    let addr = addr.to_string();
    net::spawn(move || Done::Greeted {
        result: net::hello(&addr),
        addr,
    });
}

/// Copy a file of `d` into the Downloads folder.
pub fn fetch(d: &Device, e: &Entry) {
    let (addr, code, path, name, peer) = (
        d.addr.clone(),
        d.code.clone(),
        e.path.clone(),
        e.name.clone(),
        d.name.clone(),
    );
    net::spawn(move || {
        let result = net::download(&addr, &code, &path, &store::downloads());
        if let Ok(p) = &result {
            store::log(
                "téléchargé",
                &name,
                &peer,
                std::fs::metadata(p).map_or(0, |m| m.len()),
            );
        }
        Done::Fetched { name, result }
    });
}

/// Send local files into folder `dir` of `d`.
pub fn send(d: &Device, dir: &str, files: &[String], by: &str) {
    for file in files {
        let (addr, code, dir, file, by, to) = (
            d.addr.clone(),
            d.code.clone(),
            dir.to_string(),
            file.clone(),
            by.to_string(),
            d.name.clone(),
        );
        net::spawn(move || {
            let path = std::path::PathBuf::from(&file);
            let result = net::upload(&addr, &code, &dir, &path, &by);
            if let Ok(name) = &result {
                store::log(
                    "envoyé",
                    name,
                    &to,
                    std::fs::metadata(&path).map_or(0, |m| m.len()),
                );
            }
            Done::Sent {
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                to,
                result,
            }
        });
    }
}

/// Copy a file of one machine to another: through this one.
pub fn relay(from: &Device, e: &Entry, to: &Device, by: &str) {
    let (f, t, e, by) = (from.clone(), to.clone(), e.clone(), by.to_string());
    net::spawn(move || {
        let tmp = std::env::temp_dir().join(format!("rxfiles-{}", net::now()));
        let result = net::download(&f.addr, &f.code, &e.path, &tmp).and_then(|p| {
            let sent = net::upload(&t.addr, &t.code, "", &p, &by);
            let _ = std::fs::remove_dir_all(&tmp);
            sent
        });
        if result.is_ok() {
            store::log("envoyé", &e.name, &t.name, e.size);
        }
        Done::Sent {
            name: e.name.clone(),
            to: t.name.clone(),
            result,
        }
    });
}

pub fn take_done() -> Vec<Done> {
    net::take_done()
}

/// Les machines entendues sur le réseau local, en ligne d'abord.
pub fn peers() -> Vec<Peer> {
    discovery::peers()
}

/// Inviter la machine à `addr` : elle accepte ou refuse, et chacune garde le
/// code de l'autre si elle accepte.
pub fn ask_invite(addr: &str) {
    let (addr, me) = (addr.to_string(), net::node().share.lock().unwrap().clone());
    let my_port = port();
    net::spawn(move || Done::Invited {
        result: net::invite(&addr, &me, my_port),
        addr,
    });
}

/// Répondre depuis la fenêtre à l'invitation `id`.
pub fn answer_invite(id: u64, accepted: bool) {
    net::answer_invite(id, accepted);
}

/// `devices` avec `d` : une machine à la même adresse est remplacée.
pub fn with_device(devices: &[Device], d: &Device) -> Vec<Device> {
    devices
        .iter()
        .filter(|x| x.addr != d.addr)
        .cloned()
        .chain([d.clone()])
        .collect()
}

pub fn is_paired(devices: &[Device], addr: &str) -> bool {
    devices.iter().any(|d| d.addr == addr)
}

/// « il y a 12 s », « il y a 3 min ».
pub fn quiet_label(secs: u64) -> String {
    if secs < 60 {
        format!("vue il y a {secs} s")
    } else {
        format!("vue il y a {} min", secs / 60)
    }
}

pub fn pick_files() -> Vec<String> {
    let ask = rustx::dialog::Ask::new("Choisir les fichiers à envoyer");
    rustx::dialog::open(ask)
        .map(|v| {
            v.into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Open a file of this machine with the program the system picks.
pub fn open_local(me: &Me, e: &Entry) -> Result<(), String> {
    let path =
        net::resolve(std::path::Path::new(&me.root), &e.path).ok_or("Fichier introuvable.")?;
    rustx::os::shell::open_url(&path.to_string_lossy()).map_err(|err| err.to_string())
}

/// Drag a file of this machine out of the window, into a file manager
/// or another application. Called while the button is held.
pub fn drag_local(me: &Me, e: &Entry) -> Result<(), String> {
    let path =
        net::resolve(std::path::Path::new(&me.root), &e.path).ok_or("Fichier introuvable.")?;
    rustx::drag::start(rustx::drag::Drag::files([path]))
        .map(drop)
        .map_err(|err| err.to_string())
}

/// Who a sent file says it is from: the owner's address, else the machine.
pub fn sender(me: &Me) -> String {
    if me.email.trim().is_empty() {
        me.name.clone()
    } else {
        me.email.trim().to_string()
    }
}

/// The table's columns; the date gives way to the file's panel.
pub fn columns(panel: bool) -> &'static str {
    if panel {
        "grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)_84px_84px]"
    } else {
        "grid-cols-[minmax(0,1.15fr)_minmax(0,1fr)_110px_170px_96px]"
    }
}

/// This machine on the local network, as another one would type it.
pub fn lan_address() -> Option<String> {
    // No packet leaves: `connect` on UDP only picks the interface a route would use.
    let socket = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| format!("{ip}:{}", port()))
}

pub fn downloads_label() -> String {
    store::downloads().to_string_lossy().to_string()
}

// ---- the page's lists ---------------------------------------------------------

/// The machine at `addr`, or an empty one.
pub fn find(all: &[Device], addr: &str) -> Device {
    all.iter()
        .find(|d| d.addr == addr)
        .cloned()
        .unwrap_or_default()
}

/// What is known of folder `path` on `addr`.
pub fn cached(tree: &[(String, String, Vec<Entry>)], addr: &str, path: &str) -> Vec<Entry> {
    tree.iter()
        .find(|t| t.0 == addr && t.1 == path)
        .map(|t| t.2.clone())
        .unwrap_or_default()
}

pub fn is_cached(tree: &[(String, String, Vec<Entry>)], addr: &str, path: &str) -> bool {
    tree.iter().any(|t| t.0 == addr && t.1 == path)
}

pub fn with_listing(
    tree: &[(String, String, Vec<Entry>)],
    addr: &str,
    path: &str,
    entries: Vec<Entry>,
) -> Vec<(String, String, Vec<Entry>)> {
    let mut out: Vec<_> = tree
        .iter()
        .filter(|t| !(t.0 == addr && t.1 == path))
        .cloned()
        .collect();
    out.push((addr.to_string(), path.to_string(), entries));
    out
}

pub fn toggled(list: &[String], item: &str) -> Vec<String> {
    if list.iter().any(|i| i == item) {
        list.iter().filter(|i| *i != item).cloned().collect()
    } else {
        list.iter().cloned().chain([item.to_string()]).collect()
    }
}

pub fn has(list: &[String], item: &str) -> bool {
    list.iter().any(|i| i == item)
}

/// The words on one file of one machine.
pub fn tags_of(tags: &[(String, String, String)], machine: &str, path: &str) -> Vec<String> {
    tags.iter()
        .filter(|t| t.0 == machine && t.1 == path)
        .map(|t| t.2.clone())
        .collect()
}

/// The entry at `path` among what is known of its folder.
pub fn entry_at(
    tree: &[(String, String, Vec<Entry>)],
    recent: &[Entry],
    found: &[Entry],
    addr: &str,
    path: &str,
) -> Option<Entry> {
    cached(tree, addr, &parent_of(path))
        .into_iter()
        .chain(recent.iter().cloned())
        .chain(found.iter().cloned())
        .find(|e| e.path == path)
}

// ---- what the page shows ------------------------------------------------------

pub fn size_label(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["o", "Ko", "Mo", "Go", "To"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} o")
    } else {
        format!("{:.1} {}", v, UNITS[unit]).replace('.', ",")
    }
}

const MONTHS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];

/// Year, month, day of a count of days since 1970.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `23 déc. 2026, 14:05`. shortcut: UTC, as std knows no time zone.
/// Unix seconds on this machine's wall clock: what a date is shown in.
fn local(secs: u64) -> i64 {
    secs as i64 + rustx::system::utc_offset_at(secs as i64)
}

pub fn date_label(secs: u64) -> String {
    clock_label(local(secs))
}

fn clock_label(local: i64) -> String {
    let (y, m, d) = civil(local.div_euclid(86_400));
    let minute = local.rem_euclid(86_400) / 60;
    format!(
        "{d} {} {y}, {:02}:{:02}",
        MONTHS[m as usize - 1],
        minute / 60,
        minute % 60
    )
}

pub fn day_label(days: i64) -> String {
    let (_, m, d) = civil(days);
    format!("{d} {}", MONTHS[m as usize - 1])
}

pub fn kind_label(name: &str) -> String {
    net::kind_of(name).to_string()
}

pub fn kinds_label(n: u32) -> String {
    if n == 1 {
        "1 type".to_string()
    } else {
        format!("{n} types")
    }
}

pub fn parent_of(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(p, _)| p.to_string())
        .unwrap_or_default()
}

pub fn name_of(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// The folders from the root down to `path`: (name, path).
pub fn crumbs(path: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut at = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        at = if at.is_empty() {
            part.to_string()
        } else {
            format!("{at}/{part}")
        };
        out.push((part.to_string(), at.clone()));
    }
    out
}

pub fn initial(who: &str) -> String {
    who.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

/// One slice of the storage chart; the names are what recharts reads.
#[derive(ToValue, Clone)]
pub struct Slice {
    pub name: String,
    pub value: f64,
    pub fill: String,
}

pub fn color_of(kind: &str) -> &'static str {
    match kind {
        "Images" => "#e5484d",
        "Vidéos" => "#f76b15",
        "Audio" => "#ffc53d",
        "Documents" => "#e5e5e5",
        "Archives" => "#8e8e8e",
        "Code" => "#3e63dd",
        _ => "#5b5b5b",
    }
}

pub fn slices(usage: &[Usage]) -> Vec<Slice> {
    usage
        .iter()
        .map(|u| Slice {
            name: u.kind.clone(),
            value: u.bytes as f64,
            fill: color_of(&u.kind).to_string(),
        })
        .collect()
}

/// Transfers of one day; the names are what recharts reads.
#[derive(ToValue, Clone)]
pub struct Day {
    pub day: String,
    pub sent: f64,
    pub received: f64,
}

/// The last `n` days, oldest first: files sent and files received.
pub fn per_day(log: &[Transfer], n: i64) -> Vec<Day> {
    let today = local(net::now()).div_euclid(86_400);
    (0..n)
        .rev()
        .map(|back| {
            let d = today - back;
            let of = |kinds: &[&str]| {
                log.iter()
                    .filter(|t| {
                        local(t.at).div_euclid(86_400) == d && kinds.contains(&t.kind.as_str())
                    })
                    .count() as f64
            };
            Day {
                day: day_label(d),
                sent: of(&["envoyé"]),
                received: of(&["reçu", "téléchargé"]),
            }
        })
        .collect()
}

/// A tag's files, on any machine: (machine, path).
pub fn tagged(tags: &[(String, String, String)], word: &str) -> Vec<(String, String)> {
    tags.iter()
        .filter(|t| t.2 == word)
        .map(|t| (t.0.clone(), t.1.clone()))
        .collect()
}

/// Every word with how many files carry it.
pub fn tag_counts(tags: &[(String, String, String)]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for t in tags {
        match out.iter_mut().find(|o| o.0 == t.2) {
            Some(o) => o.1 += 1,
            None => out.push((t.2.clone(), 1)),
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

#[rustx::main]
fn main() -> Result<(), rustx::Error> {
    // Le nom reste « Fichiers » : le dossier des données (codes, machines
    // appairées) porte le nom de la fenêtre. « Remote Share » est la marque.
    // Version, description et auteur viennent de Cargo.toml.
    let app = App::new(
        Config::new("Fichiers")
            .size(1440, 900)
            .zoom(0.8)
            .frameless()
            .icon("assets/icon.ico")
            .permissions(&["network", "files"]),
    )?;
    let mut me = store::load_me();
    // A headless run (CI, `scripts/headless.sh`) neither serves the disk to
    // the network (only to itself, on 127.0.0.1) nor announces itself there, and it browses a folder of
    // its own instead of the machine: `App::new` has already moved into
    // the run's sandbox, so the working directory is that folder.
    let headless = std::env::var_os("RUSTX_HEADLESS").is_some();
    if headless {
        let here = std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir());
        let _ = std::fs::create_dir_all(here.join("Documents"));
        let _ = std::fs::write(here.join("Documents/notes.txt"), "remote-files headless\n");
        let _ = std::fs::write(here.join("rapport.pdf"), b"%PDF-1.4\n");
        me.root = here.to_string_lossy().into_owned();
    }
    share(&me);
    let wanted = std::env::var("RXFILES_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(7878);
    index::keep(me.root.clone().into());
    if headless {
        if let Some(p) = net::serve_here() {
            let _ = PORT.set(p);
        }
        return app.run();
    }
    if let Some(p) = net::serve(wanted) {
        let _ = PORT.set(p);
        discovery::run(
            p,
            std::sync::Arc::new(|| net::node().share.lock().unwrap().name.clone()),
        );
    }
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_dates_and_paths_read_as_french() {
        assert_eq!(size_label(512), "512 o");
        assert_eq!(size_label(1536), "1,5 Ko");
        assert_eq!(clock_label(0), "1 janv. 1970, 00:00");
        assert_eq!(clock_label(1_798_000_000), "23 déc. 2026, 04:26");
        assert_eq!(
            crumbs("a/b/c").last().map(|c| c.1.clone()),
            Some("a/b/c".to_string())
        );
        assert_eq!(parent_of("a/b"), "a");
        assert_eq!(parent_of("a"), "");
        assert_eq!(initial("mega_jamal@gmail.com"), "M");
    }

    #[test]
    fn tags_are_counted_across_machines() {
        let tags = vec![
            ("pc".to_string(), "a.pdf".to_string(), "cv".to_string()),
            ("mac".to_string(), "b.pdf".to_string(), "cv".to_string()),
            ("pc".to_string(), "c.png".to_string(), "photo".to_string()),
        ];
        assert_eq!(tag_counts(&tags)[0], ("cv".to_string(), 2));
        assert_eq!(
            tagged(&tags, "photo"),
            vec![("pc".to_string(), "c.png".to_string())]
        );
    }
}

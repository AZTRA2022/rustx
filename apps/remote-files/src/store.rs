//! What the explorer keeps on this machine, in its data folder: who it
//! is, the machines it pairs with, the tags, and what it sent and got.

use std::path::PathBuf;

fn escape(field: &str) -> String {
    field
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Lines of tab-separated fields.
pub fn read_rows(file: &str) -> Vec<Vec<String>> {
    let text = rustx::data::read_text(file)
        .ok()
        .flatten()
        .unwrap_or_default();
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').map(unescape).collect())
        .collect()
}

pub fn write_rows(file: &str, rows: &[Vec<String>]) -> Option<String> {
    let text: String = rows
        .iter()
        .map(|r| r.iter().map(|f| escape(f)).collect::<Vec<_>>().join("\t") + "\n")
        .collect();
    rustx::data::write_text(file, &text)
        .err()
        .map(|e| e.to_string())
}

pub fn read_pairs(file: &str) -> Vec<(String, String)> {
    read_rows(file)
        .into_iter()
        .filter(|r| r.len() >= 2)
        .map(|r| (r[0].clone(), r[1].clone()))
        .collect()
}

pub fn write_pairs(file: &str, pairs: &[(String, String)]) -> Option<String> {
    write_rows(
        file,
        &pairs
            .iter()
            .map(|(a, b)| vec![a.clone(), b.clone()])
            .collect::<Vec<_>>(),
    )
}

/// This machine: its name on the network, its owner's address, the root
/// it serves and the code another machine needs to read it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Me {
    pub name: String,
    pub email: String,
    pub root: String,
    pub code: String,
}

/// Six digits nobody can guess from outside: the OS seeds `RandomState`.
pub fn new_code() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    format!("{:06}", h.finish() % 1_000_000)
}

pub fn host_name() -> String {
    let from_file = std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string());
    from_file
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "Cet ordinateur".to_string())
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// What is served: the whole machine, `/` (the system drive on Windows).
/// Hidden names and the kernel's folders stay out: see `net::resolve`.
pub fn machine_root() -> String {
    if cfg!(windows) {
        std::env::var("SystemDrive").map_or("C:\\".to_string(), |d| format!("{d}\\"))
    } else {
        "/".to_string()
    }
}

pub fn downloads() -> PathBuf {
    let d = home().join("Downloads");
    if d.is_dir() {
        d
    } else {
        home().join("Téléchargements")
    }
}

pub fn load_me() -> Me {
    let pairs = read_pairs("me.tsv");
    let get = |k: &str| {
        pairs
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let mut me = Me {
        name: get("name"),
        email: get("email"),
        root: get("root"),
        code: get("code"),
    };
    if me.name.is_empty() {
        me.name = host_name();
    }
    // A copy that shared one folder now shares the machine.
    me.root = machine_root();
    if me.code.len() != 6 {
        me.code = new_code();
    }
    let _ = save_me(&me);
    me
}

pub fn save_me(me: &Me) -> Option<String> {
    write_pairs(
        "me.tsv",
        &[
            ("name".into(), me.name.clone()),
            ("email".into(), me.email.clone()),
            ("root".into(), me.root.clone()),
            ("code".into(), me.code.clone()),
        ],
    )
}

/// A machine paired with this one.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Device {
    pub name: String,
    pub addr: String,
    pub code: String,
    pub email: String,
}

pub fn load_devices() -> Vec<Device> {
    read_rows("devices.tsv")
        .into_iter()
        .filter(|r| r.len() >= 3)
        .map(|r| Device {
            name: r[0].clone(),
            addr: r[1].clone(),
            code: r[2].clone(),
            email: r.get(3).cloned().unwrap_or_default(),
        })
        .collect()
}

pub fn save_devices(all: &[Device]) -> Option<String> {
    write_rows(
        "devices.tsv",
        &all.iter()
            .map(|d| {
                vec![
                    d.name.clone(),
                    d.addr.clone(),
                    d.code.clone(),
                    d.email.clone(),
                ]
            })
            .collect::<Vec<_>>(),
    )
}

/// A tag: the machine, the path, the word.
pub fn load_tags() -> Vec<(String, String, String)> {
    read_rows("tags.tsv")
        .into_iter()
        .filter(|r| r.len() >= 3)
        .map(|r| (r[0].clone(), r[1].clone(), r[2].clone()))
        .collect()
}

pub fn save_tags(all: &[(String, String, String)]) -> Option<String> {
    write_rows(
        "tags.tsv",
        &all.iter()
            .map(|(a, b, c)| vec![a.clone(), b.clone(), c.clone()])
            .collect::<Vec<_>>(),
    )
}

/// One transfer: when, what kind (`téléchargé`, `envoyé`, `reçu`), the file, the other side, the bytes.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Transfer {
    pub at: u64,
    pub kind: String,
    pub name: String,
    pub peer: String,
    pub bytes: u64,
}

pub fn log(kind: &str, name: &str, peer: &str, bytes: u64) {
    let mut rows = read_rows("activity.tsv");
    rows.push(vec![
        crate::net::now().to_string(),
        kind.to_string(),
        name.to_string(),
        peer.to_string(),
        bytes.to_string(),
    ]);
    // The last thousand are enough for the charts and the list.
    let skip = rows.len().saturating_sub(1000);
    let _ = write_rows("activity.tsv", &rows[skip..]);
}

pub fn load_activity() -> Vec<Transfer> {
    read_rows("activity.tsv")
        .into_iter()
        .filter(|r| r.len() >= 5)
        .map(|r| Transfer {
            at: r[0].parse().unwrap_or(0),
            kind: r[1].clone(),
            name: r[2].clone(),
            peer: r[3].clone(),
            bytes: r[4].parse().unwrap_or(0),
        })
        .collect()
}

//! The network of the explorer: each copy serves its machine's files over
//! HTTP on the local network, tells the network it is there over UDP,
//! and asks the others for theirs.
//!
//! Every request but `/api/hello` carries the pairing code of the
//! machine it asks (`X-Code`), and an address that gets it wrong five
//! times waits a minute. A path is resolved inside the served root, never
//! through a hidden name (`.ssh`, `.config`) nor the kernel's folders.
//!
//! Deux routes se passent de code : `/api/hello` (qui je suis) et
//! `/api/invite`, qui ne rend le code qu'une fois l'invitation acceptée par
//! l'utilisateur (voir `invite.rs`). La découverte est dans `discovery.rs`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::invite::{self, Answer, Invitation};
use crate::store::Device;

/// One entry of a shared folder.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct Entry {
    pub name: String,
    /// From the shared folder's root, with `/`.
    pub path: String,
    pub dir: bool,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: u64,
    /// For a folder: what it holds, and how many kinds of file.
    pub count: u32,
    pub kinds: u32,
    /// For a folder: how many folders it holds.
    pub dirs: u32,
    /// Who sent it here, when it came over the network.
    pub by: String,
}

/// What a machine says about itself without a code.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct Hello {
    pub name: String,
    pub email: String,
}

/// Bytes by kind of file.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct Usage {
    pub kind: String,
    pub bytes: u64,
    pub files: u32,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// ---- paths ----------------------------------------------------------

/// `rel` inside `root`, or nothing when it would leave it or go through
/// a hidden name or one of the kernel's folders.
pub fn resolve(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for part in Path::new(rel.trim_start_matches('/')).components() {
        match part {
            Component::Normal(p) if p.to_string_lossy().starts_with('.') => return None,
            Component::Normal(p)
                if out == root && crate::index::VIRTUAL.contains(&&*p.to_string_lossy()) =>
            {
                return None;
            }
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    // A link inside the folder may point out of it: the real path decides.
    let real = out.canonicalize().ok()?;
    let base = root.canonicalize().ok()?;
    real.starts_with(&base).then_some(real)
}

/// A name for a file sent here: its last part, never a path.
pub fn clean_name(name: &str) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next()?.trim();
    (!base.is_empty() && base != "." && base != ".." && !base.contains('\0'))
        .then(|| base.to_string())
}

/// `name` in `dir`, or `name (2)`, `name (3)`… when it is taken.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

pub fn kind_of(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "heic" | "tiff" => "Images",
        "mp4" | "mkv" | "mov" | "avi" | "webm" => "Vidéos",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => "Audio",
        "pdf" | "doc" | "docx" | "odt" | "txt" | "md" | "rtf" | "xls" | "xlsx" | "ods" | "csv"
        | "ppt" | "pptx" | "odp" | "fig" => "Documents",
        "zip" | "tar" | "gz" | "7z" | "rar" | "xz" | "bz2" | "zst" => "Archives",
        "rs" | "js" | "ts" | "tsx" | "py" | "c" | "h" | "cpp" | "go" | "java" | "html" | "css"
        | "json" | "toml" | "yaml" | "yml" | "sh" => "Code",
        _ => "Autres",
    }
}

fn modified(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn rel_of(root: &Path, path: &Path) -> String {
    let base = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    path.strip_prefix(&base)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// The entries of a folder: folders first, then by name; hidden ones left out.
pub fn list(root: &Path, rel: &str, uploads: &[(String, String)]) -> Option<Vec<Entry>> {
    let dir = resolve(root, rel)?;
    let mut out = Vec::new();
    for item in std::fs::read_dir(&dir).ok()?.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || (rel.trim_matches('/').is_empty() && crate::index::VIRTUAL.contains(&name.as_str()))
        {
            continue;
        }
        let Ok(meta) = item.metadata() else { continue };
        let path = rel_of(root, &item.path());
        let (mut count, mut kinds, mut dirs) = (0, 0, 0);
        if meta.is_dir() {
            let mut seen: Vec<String> = Vec::new();
            for inner in std::fs::read_dir(item.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                let n = inner.file_name().to_string_lossy().to_string();
                if n.starts_with('.') {
                    continue;
                }
                count += 1;
                if inner.file_type().is_ok_and(|t| t.is_dir()) {
                    dirs += 1;
                }
                if inner.file_type().is_ok_and(|t| t.is_file()) {
                    let ext = n
                        .rsplit_once('.')
                        .map(|(_, e)| e.to_ascii_lowercase())
                        .unwrap_or_default();
                    if !seen.contains(&ext) {
                        seen.push(ext);
                    }
                }
            }
            kinds = seen.len() as u32;
        }
        let by = uploads
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, b)| b.clone())
            .unwrap_or_default();
        out.push(Entry {
            name,
            path,
            dir: meta.is_dir(),
            size: meta.len(),
            modified: modified(&meta),
            count,
            kinds,
            dirs,
            by,
        });
    }
    out.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Some(out)
}

/// Every file under the root, walked breadth first, at most `limit` looked at.
fn walk(root: &Path, limit: usize, mut each: impl FnMut(&Path, &std::fs::Metadata)) {
    let mut queue = VecDeque::from([root.to_path_buf()]);
    let mut seen = 0;
    while let Some(dir) = queue.pop_front() {
        for item in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > limit {
                return;
            }
            let name = item.file_name().to_string_lossy().to_string();
            if name.starts_with('.')
                || (dir == root && crate::index::VIRTUAL.contains(&name.as_str()))
            {
                continue;
            }
            // Links are not followed: a link to `/` would walk the disk.
            let Ok(kind) = item.file_type() else { continue };
            if kind.is_dir() {
                queue.push_back(item.path());
            } else if kind.is_file()
                && let Ok(meta) = item.metadata()
            {
                each(&item.path(), &meta);
            }
        }
    }
}

/// The user's folder, from the root: where the files a person changes
/// live, not the system's logs and caches.
pub fn home_of(root: &Path) -> String {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    home.and_then(|h| h.canonicalize().ok())
        .map(|h| rel_of(root, &h))
        .unwrap_or_default()
}

/// The files changed last in the user's folder, newest first.
pub fn recent(root: &Path, uploads: &[(String, String)], limit: usize) -> Vec<Entry> {
    let mut all: Vec<Entry> = Vec::new();
    let home = resolve(root, &home_of(root)).unwrap_or_else(|| root.to_path_buf());
    walk(&home, 20_000, |path, meta| {
        let rel = rel_of(root, path);
        let by = uploads
            .iter()
            .find(|(p, _)| *p == rel)
            .map(|(_, b)| b.clone())
            .unwrap_or_default();
        all.push(Entry {
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            path: rel,
            size: meta.len(),
            modified: modified(meta),
            by,
            ..Entry::default()
        });
    });
    all.sort_by_key(|a| std::cmp::Reverse(a.modified));
    all.truncate(limit);
    all
}

/// Files whose name holds `query`, case ignored.
pub fn search(root: &Path, query: &str, limit: usize) -> Vec<Entry> {
    let q = query.to_lowercase();
    let mut out = Vec::new();
    walk(root, 50_000, |path, meta| {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if out.len() < limit && name.to_lowercase().contains(&q) {
            out.push(Entry {
                name,
                path: rel_of(root, path),
                dir: false,
                size: meta.len(),
                modified: modified(meta),
                ..Entry::default()
            });
        }
    });
    out
}

pub fn usage(root: &Path) -> Vec<Usage> {
    let mut out: Vec<Usage> = Vec::new();
    walk(root, 50_000, |path, meta| {
        let kind = kind_of(&path.to_string_lossy());
        match out.iter_mut().find(|u| u.kind == kind) {
            Some(u) => {
                u.bytes += meta.len();
                u.files += 1;
            }
            None => out.push(Usage {
                kind: kind.to_string(),
                bytes: meta.len(),
                files: 1,
            }),
        }
    });
    out.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    out
}

// ---- HTTP, the little of it this needs --------------------------------

pub fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn query_of(target: &str) -> (String, Vec<(String, String)>) {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let pairs = query.split('&').filter(|p| !p.is_empty()).map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (decode(k), decode(v))
    });
    (path.to_string(), pairs.collect())
}

struct Request {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    code: String,
    length: u64,
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let (path, query) = query_of(parts.next()?);
    let (mut code, mut length) = (String::new(), 0);
    for _ in 0..64 {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = header.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "x-code" => code = v.trim().to_string(),
                "content-length" => length = v.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    Some(Request {
        method,
        path,
        query,
        code,
        length,
    })
}

fn reply(stream: &mut TcpStream, status: u16, kind: &str, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(body));
}

fn json(stream: &mut TcpStream, value: &impl Serialize) {
    reply(
        stream,
        200,
        "application/json",
        &serde_json::to_vec(value).unwrap_or_default(),
    );
}

/// What the server knows: the root it serves, its code, who it is.
#[derive(Clone, Debug, Default)]
pub struct Share {
    pub root: PathBuf,
    pub code: String,
    pub name: String,
    pub email: String,
}

/// Ce qu'on fait d'une invitation : la présenter (la réponse passe par
/// `Invitation::answer`), dire qu'elle est close, et garder la machine qui a
/// donné son code. Injectable : les tests répondent sans notification.
pub struct Hooks {
    pub ask: Box<dyn Fn(Invitation) + Send + Sync>,
    pub settled: Box<dyn Fn(u64) + Send + Sync>,
    pub paired: Box<dyn Fn(Device) + Send + Sync>,
}

/// Un serveur : ce qu'il sert et ce dont il se souvient. L'application en a
/// un ([`node`]) ; un test en monte deux.
pub struct Node {
    pub share: Mutex<Share>,
    wrong: Mutex<Vec<(IpAddr, u32, u64)>>,
    limit: Mutex<invite::Limit>,
    accepted: Mutex<invite::Accepted>,
    pending: Mutex<Vec<(u64, Answer)>>,
    next: AtomicU64,
    /// Le temps laissé pour répondre à une invitation.
    pub timeout: Duration,
    hooks: Hooks,
}

impl Node {
    pub fn new(share: Share, hooks: Hooks) -> Node {
        Node {
            share: Mutex::new(share),
            wrong: Mutex::new(Vec::new()),
            limit: Mutex::new(invite::Limit::default()),
            accepted: Mutex::new(invite::Accepted::default()),
            pending: Mutex::new(Vec::new()),
            next: AtomicU64::new(0),
            timeout: invite::TIMEOUT,
            hooks,
        }
    }

    /// Répondre à l'invitation `id`, si elle attend encore.
    pub fn answer(&self, id: u64, accepted: bool) {
        if let Some((_, a)) = self.pending.lock().unwrap().iter().find(|(i, _)| *i == id) {
            a.give(accepted);
        }
    }
}

/// Le serveur de l'application : ses invitations passent par une
/// notification du système et par la fenêtre.
pub fn node() -> &'static Arc<Node> {
    static NODE: OnceLock<Arc<Node>> = OnceLock::new();
    NODE.get_or_init(|| {
        let hooks = Hooks {
            ask: Box::new(ask_user),
            settled: Box::new(|id| done().lock().unwrap().push(Done::Settled { id })),
            paired: Box::new(|device| done().lock().unwrap().push(Done::Paired { device })),
        };
        Arc::new(Node::new(Share::default(), hooks))
    })
}

/// Montrer l'invitation dans la fenêtre et dans une notification avec ses
/// deux boutons ; la première réponse compte.
fn ask_user(inv: Invitation) {
    done().lock().unwrap().push(Done::Asked {
        id: inv.id,
        name: inv.name.clone(),
        addr: inv.addr.clone(),
    });
    std::thread::spawn(move || {
        use rustx::os::notify;
        if !notify::can_ask() {
            return;
        }
        let mut who = if inv.name.is_empty() {
            inv.addr.clone()
        } else {
            inv.name.clone()
        };
        if !inv.email.is_empty() {
            who = format!("{who} <{}>", inv.email);
        }
        let what = notify::What::new(
            format!("{who} vous invite"),
            format!(
                "{who} ({}) veut s'associer à cet ordinateur. Accepter lui ouvre vos fichiers et vous ouvre les siens.",
                inv.addr
            ),
        );
        // Fermée ou expirée : la fenêtre peut encore répondre, sinon le délai.
        match notify::ask(
            what,
            &[
                notify::Action::new("accept", "Accepter"),
                notify::Action::new("refuse", "Refuser"),
            ],
        ) {
            Ok(Some(c)) if c == "accept" => inv.answer.give(true),
            Ok(Some(c)) if c == "refuse" => inv.answer.give(false),
            _ => {}
        }
    });
}

/// Répondre depuis la fenêtre.
pub fn answer_invite(id: u64, accepted: bool) {
    node().answer(id, accepted);
}

/// Change what is served, while it is served.
pub fn set_share(s: Share) {
    *node().share.lock().unwrap() = s;
}

/// Files that came over the network: path, who sent it.
fn uploads() -> &'static Mutex<Vec<(String, String)>> {
    static UPLOADS: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
    UPLOADS.get_or_init(|| Mutex::new(crate::store::read_pairs("received.tsv")))
}

/// Six digits are a million guesses: five wrong in a row, and the address
/// waits a minute before the next try. `wrong`: addresses that gave a wrong
/// code, how many times, the last one when.
fn code_checks(
    wrong: &mut Vec<(IpAddr, u32, u64)>,
    from: IpAddr,
    given: &str,
    code: &str,
) -> Result<(), u16> {
    let at = wrong.iter().position(|w| w.0 == from);
    if let Some(i) = at
        && wrong[i].1 >= 5
        && now() < wrong[i].2 + 60
    {
        return Err(429);
    }
    if !code.is_empty() && given == code {
        wrong.retain(|w| w.0 != from);
        return Ok(());
    }
    match at {
        Some(i) => {
            wrong[i] = (
                from,
                if now() < wrong[i].2 + 60 {
                    wrong[i].1 + 1
                } else {
                    1
                },
                now(),
            )
        }
        None => wrong.push((from, 1, now())),
    }
    Err(403)
}

/// Un texte venu d'ailleurs, montré à l'utilisateur : court et sans contrôle.
fn short(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Ce que la machine invitée rend quand elle accepte.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
struct Welcome {
    name: String,
    email: String,
    code: String,
}

/// `GET /api/invite` : présenter l'invitation, attendre la réponse, et ne
/// rendre le code qu'à un « Accepter ».
fn invited(node: &Node, stream: &mut TcpStream, from: IpAddr, get: &dyn Fn(&str) -> String) {
    let port = get("port").parse::<u16>().unwrap_or(0);
    if port == 0 {
        return reply(stream, 400, "text/plain", b"no port");
    }
    if !node.limit.lock().unwrap().allow(from, now()) {
        return reply(
            stream,
            429,
            "text/plain",
            "Trop d'invitations depuis cette adresse : réessayez plus tard.".as_bytes(),
        );
    }
    let id = node.next.fetch_add(1, Ordering::Relaxed) + 1;
    let answer = Answer::default();
    node.pending.lock().unwrap().push((id, answer.clone()));
    (node.hooks.ask)(Invitation {
        id,
        name: short(&get("name")),
        email: short(&get("email")),
        addr: SocketAddr::new(from, port).to_string(),
        answer: answer.clone(),
    });
    let got = answer.wait(node.timeout);
    node.pending.lock().unwrap().retain(|(i, _)| *i != id);
    node.limit.lock().unwrap().done(from);
    (node.hooks.settled)(id);
    match got {
        Some(true) => {
            node.accepted.lock().unwrap().add(from, now());
            let s = node.share.lock().unwrap().clone();
            json(
                stream,
                &Welcome {
                    name: s.name,
                    email: s.email,
                    code: s.code,
                },
            );
        }
        Some(false) => reply(stream, 403, "text/plain", "Invitation refusée.".as_bytes()),
        None => reply(
            stream,
            408,
            "text/plain",
            "Pas de réponse à l'invitation.".as_bytes(),
        ),
    }
}

fn handle(stream: TcpStream, node: &Node) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut stream = stream;
    let Some(req) = read_request(&mut reader) else {
        return;
    };
    let s = node.share.lock().unwrap().clone();
    if req.path == "/api/hello" {
        return json(
            &mut stream,
            &Hello {
                name: s.name,
                email: s.email,
            },
        );
    }
    let from = stream
        .peer_addr()
        .map_or(IpAddr::from([0, 0, 0, 0]), |a| a.ip());
    let get = |k: &str| {
        req.query
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    if req.path == "/api/invite" {
        return invited(node, &mut stream, from, &get);
    }
    let checked = code_checks(&mut node.wrong.lock().unwrap(), from, &req.code, &s.code);
    match checked {
        Ok(()) => {}
        Err(429) => {
            return reply(
                &mut stream,
                429,
                "text/plain",
                "Trop de codes faux : réessayez dans une minute.".as_bytes(),
            );
        }
        Err(_) => return reply(&mut stream, 403, "text/plain", b"wrong pairing code"),
    }
    let received = uploads().lock().unwrap().clone();
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/list") => match list(&s.root, &get("path"), &received) {
            Some(entries) => json(&mut stream, &entries),
            None => reply(&mut stream, 404, "text/plain", b"no such folder"),
        },
        // The index answers once built; until then, a walk of the first files.
        ("GET", "/api/recent") => match crate::index::get() {
            Some(ix) => {
                let mut found = ix.recent(&home_of(&s.root), 12);
                for e in &mut found {
                    e.by = received
                        .iter()
                        .find(|(p, _)| *p == e.path)
                        .map(|(_, b)| b.clone())
                        .unwrap_or_default();
                }
                json(&mut stream, &found)
            }
            None => json(&mut stream, &recent(&s.root, &received, 12)),
        },
        ("GET", "/api/search") => match crate::index::get() {
            Some(ix) => json(&mut stream, &ix.search(&get("q"), 200)),
            None => json(&mut stream, &search(&s.root, &get("q"), 200)),
        },
        ("GET", "/api/usage") => match crate::index::get() {
            Some(ix) => json(&mut stream, &ix.usage()),
            None => json(&mut stream, &usage(&s.root)),
        },
        ("GET", "/api/file") => {
            let Some(path) = resolve(&s.root, &get("path")).filter(|p| p.is_file()) else {
                return reply(&mut stream, 404, "text/plain", b"no such file");
            };
            let Ok(mut file) = std::fs::File::open(&path) else {
                return reply(&mut stream, 404, "text/plain", b"cannot read");
            };
            let size = file.metadata().map_or(0, |m| m.len());
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
            );
            if stream.write_all(head.as_bytes()).is_ok() {
                let _ = std::io::copy(&mut file, &mut stream);
            }
        }
        ("POST", "/api/upload") => {
            // A file sent to no folder in particular lands in Downloads.
            let dir = if get("path").is_empty() {
                let d = crate::store::downloads();
                let _ = std::fs::create_dir_all(&d);
                d.canonicalize().ok()
            } else {
                resolve(&s.root, &get("path")).filter(|p| p.is_dir())
            };
            let (Some(dir), Some(name)) = (dir, clean_name(&get("name"))) else {
                return reply(&mut stream, 400, "text/plain", b"bad folder or name");
            };
            let target = free_name(&dir, &name);
            let Ok(mut file) = std::fs::File::create(&target) else {
                return reply(&mut stream, 400, "text/plain", b"cannot write");
            };
            let copied = std::io::copy(&mut (&mut reader).take(req.length), &mut file).unwrap_or(0);
            if copied != req.length {
                drop(file);
                let _ = std::fs::remove_file(&target);
                return reply(&mut stream, 400, "text/plain", b"upload cut short");
            }
            let by = get("by");
            let rel = rel_of(&s.root, &target);
            {
                let mut all = uploads().lock().unwrap();
                all.retain(|(p, _)| *p != rel);
                all.push((rel.clone(), by.clone()));
                let _ = crate::store::write_pairs("received.tsv", &all);
            }
            crate::store::log("reçu", &name, &by, copied);
            json(&mut stream, &rel);
        }
        // Le code de la machine qui a invité, juste après notre « Accepter ».
        ("POST", "/api/paired") => {
            if !node.accepted.lock().unwrap().take(from, now()) {
                return reply(
                    &mut stream,
                    403,
                    "text/plain",
                    "Aucune invitation acceptée depuis cette adresse.".as_bytes(),
                );
            }
            let (port, code) = (get("port").parse::<u16>().unwrap_or(0), get("code"));
            if port == 0 || code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
                return reply(&mut stream, 400, "text/plain", b"bad port or code");
            }
            let addr = SocketAddr::new(from, port).to_string();
            let name = short(&get("name"));
            (node.hooks.paired)(Device {
                name: if name.is_empty() { addr.clone() } else { name },
                addr,
                code,
                email: short(&get("email")),
            });
            json(&mut stream, &true);
        }
        _ => reply(&mut stream, 404, "text/plain", b"unknown"),
    }
}

/// Serve the root from `port`, or the next free one; the port it got.
pub fn serve(port: u16) -> Option<u16> {
    serve_node(port, node().clone())
}

/// Servir `node` depuis `port`, ou le suivant libre.
pub fn serve_node(port: u16, node: Arc<Node>) -> Option<u16> {
    serve_on("0.0.0.0", port, node)
}

/// Serve the root to this machine only, on a port the system picks: what a
/// headless run browses, with nothing offered to the network.
pub fn serve_here() -> Option<u16> {
    serve_on("127.0.0.1", 0, node().clone())
}

fn serve_on(host: &str, port: u16, node: Arc<Node>) -> Option<u16> {
    let tries = if port == 0 { 0..1 } else { port..port + 20 };
    let (listener, port) = tries
        .clone()
        .find_map(|p| TcpListener::bind((host, p)).ok())
        .and_then(|l| l.local_addr().ok().map(|a| (l, a.port())))?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let node = node.clone();
            std::thread::spawn(move || handle(stream, &node));
        }
    });
    Some(port)
}

// ---- the client --------------------------------------------------------

fn connect(addr: &str) -> Result<TcpStream, String> {
    let to: SocketAddr = addr
        .to_socket_addrs()
        .map_err(|e| format!("{addr}: {e}"))?
        .next()
        .ok_or(format!("{addr}: no address"))?;
    let stream = TcpStream::connect_timeout(&to, Duration::from_secs(2))
        .map_err(|e| format!("{addr} ne répond pas ({e})"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    Ok(stream)
}

/// Send a request; the status and the body reader.
fn ask(
    addr: &str,
    code: &str,
    method: &str,
    target: &str,
    length: u64,
) -> Result<(TcpStream, BufReader<TcpStream>), String> {
    let mut stream = connect(addr)?;
    let head = format!(
        "{method} {target} HTTP/1.1\r\nHost: {addr}\r\nX-Code: {code}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(head.as_bytes())
        .map_err(|e| e.to_string())?;
    let reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    Ok((stream, reader))
}

fn read_head(reader: &mut BufReader<TcpStream>) -> Result<(u16, u64), String> {
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    let status = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("réponse illisible")?;
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).map_err(|e| e.to_string())? == 0
            || header.trim().is_empty()
        {
            break;
        }
        if let Some((k, v)) = header.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            length = v.trim().parse().unwrap_or(0);
        }
    }
    Ok((status, length))
}

fn get_json<T: for<'a> Deserialize<'a>>(addr: &str, code: &str, target: &str) -> Result<T, String> {
    let (_stream, mut reader) = ask(addr, code, "GET", target, 0)?;
    let (status, _) = read_head(&mut reader)?;
    let mut body = Vec::new();
    reader.read_to_end(&mut body).map_err(|e| e.to_string())?;
    match status {
        200 => serde_json::from_slice(&body).map_err(|e| e.to_string()),
        403 => Err("Code d'association refusé.".into()),
        _ => Err(String::from_utf8_lossy(&body).to_string()),
    }
}

pub fn hello(addr: &str) -> Result<Hello, String> {
    get_json(addr, "", "/api/hello")
}

pub fn list_remote(addr: &str, code: &str, path: &str) -> Result<Vec<Entry>, String> {
    get_json(addr, code, &format!("/api/list?path={}", encode(path)))
}

pub fn recent_remote(addr: &str, code: &str) -> Result<Vec<Entry>, String> {
    get_json(addr, code, "/api/recent")
}

pub fn search_remote(addr: &str, code: &str, q: &str) -> Result<Vec<Entry>, String> {
    get_json(addr, code, &format!("/api/search?q={}", encode(q)))
}

pub fn usage_remote(addr: &str, code: &str) -> Result<Vec<Usage>, String> {
    get_json(addr, code, "/api/usage")
}

/// Copy a file of `addr` into `dir`; where it was written.
pub fn download(addr: &str, code: &str, path: &str, dir: &Path) -> Result<PathBuf, String> {
    let name = clean_name(path).ok_or("nom de fichier invalide")?;
    let (_stream, mut reader) = ask(
        addr,
        code,
        "GET",
        &format!("/api/file?path={}", encode(path)),
        0,
    )?;
    let (status, length) = read_head(&mut reader)?;
    if status != 200 {
        return Err(if status == 403 {
            "Code d'association refusé.".into()
        } else {
            "Fichier introuvable.".into()
        });
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let target = free_name(dir, &name);
    let mut file = std::fs::File::create(&target).map_err(|e| e.to_string())?;
    let copied = std::io::copy(&mut reader.take(length), &mut file).map_err(|e| e.to_string())?;
    if copied != length {
        drop(file);
        let _ = std::fs::remove_file(&target);
        return Err("Transfert interrompu.".into());
    }
    Ok(target)
}

/// Send a local file into folder `dir` of `addr`.
pub fn upload(addr: &str, code: &str, dir: &str, file: &Path, by: &str) -> Result<String, String> {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or("pas un fichier")?;
    let mut source = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let length = source.metadata().map_err(|e| e.to_string())?.len();
    let target = format!(
        "/api/upload?path={}&name={}&by={}",
        encode(dir),
        encode(&name),
        encode(by)
    );
    let (mut stream, mut reader) = ask(addr, code, "POST", &target, length)?;
    std::io::copy(&mut source, &mut stream).map_err(|e| e.to_string())?;
    let (status, _) = read_head(&mut reader)?;
    let mut body = Vec::new();
    let _ = reader.read_to_end(&mut body);
    match status {
        200 => Ok(name),
        403 => Err("Code d'association refusé.".into()),
        _ => Err(String::from_utf8_lossy(&body).to_string()),
    }
}

// ---- invitation, côté de celle qui invite ----------------------------------

/// Inviter `addr` : attendre son « Accepter » (jusqu'à une minute), prendre
/// son code, puis lui donner le nôtre. La machine ajoutée, ou pourquoi non.
pub fn invite(addr: &str, me: &Share, my_port: u16) -> Result<Device, String> {
    let target = format!(
        "/api/invite?name={}&email={}&port={my_port}",
        encode(&me.name),
        encode(&me.email)
    );
    let (stream, mut reader) = ask(addr, "", "GET", &target, 0)?;
    let _ = stream.set_read_timeout(Some(invite::TIMEOUT + Duration::from_secs(15)));
    let (status, _) = read_head(&mut reader)?;
    let mut body = Vec::new();
    reader.read_to_end(&mut body).map_err(|e| e.to_string())?;
    let welcome: Welcome = match status {
        200 => serde_json::from_slice(&body).map_err(|e| e.to_string())?,
        404 => {
            return Err(
                "Cette machine ne connaît pas les invitations : associez-la avec son code.".into(),
            );
        }
        _ => return Err(String::from_utf8_lossy(&body).to_string()),
    };
    let target = format!(
        "/api/paired?name={}&email={}&port={my_port}&code={}",
        encode(&me.name),
        encode(&me.email),
        encode(&me.code)
    );
    let (_stream, mut reader) = ask(addr, &welcome.code, "POST", &target, 0)?;
    let (status, _) = read_head(&mut reader)?;
    if status != 200 {
        return Err("L'autre machine a accepté mais n'a pas pris notre code.".into());
    }
    let name = short(&welcome.name);
    Ok(Device {
        name: if name.is_empty() {
            addr.to_string()
        } else {
            name
        },
        addr: addr.to_string(),
        code: welcome.code,
        email: short(&welcome.email),
    })
}

// ---- jobs: the page asks, a thread answers ----------------------------------

/// What the page asked, answered.
#[derive(Clone, PartialEq, Debug)]
pub enum Done {
    Listed {
        device: String,
        path: String,
        entries: Result<Vec<Entry>, String>,
    },
    Recent {
        device: String,
        entries: Result<Vec<Entry>, String>,
    },
    Found {
        device: String,
        query: String,
        entries: Result<Vec<Entry>, String>,
    },
    Used {
        device: String,
        usage: Result<Vec<Usage>, String>,
    },
    Fetched {
        name: String,
        result: Result<PathBuf, String>,
    },
    Sent {
        name: String,
        to: String,
        result: Result<String, String>,
    },
    Greeted {
        addr: String,
        result: Result<Hello, String>,
    },
    /// Notre invitation à `addr` a eu sa réponse.
    Invited {
        addr: String,
        result: Result<Device, String>,
    },
    /// Une invitation reçue attend la réponse de l'utilisateur.
    Asked { id: u64, name: String, addr: String },
    /// Elle est close : répondue, d'ici ou par la notification, ou expirée.
    Settled { id: u64 },
    /// Une machine dont on a accepté l'invitation a donné son code.
    Paired { device: Device },
}

fn done() -> &'static Mutex<Vec<Done>> {
    static DONE: OnceLock<Mutex<Vec<Done>>> = OnceLock::new();
    DONE.get_or_init(|| Mutex::new(Vec::new()))
}

/// Run `job` on a thread of its own; its answer waits for `take_done`.
pub fn spawn(job: impl FnOnce() -> Done + Send + 'static) {
    std::thread::spawn(move || {
        let answer = job();
        done().lock().unwrap().push(answer);
    });
}

pub fn take_done() -> Vec<Done> {
    std::mem::take(&mut *done().lock().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_cannot_leave_the_shared_folder() {
        let root = std::env::temp_dir().join(format!("rxf-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/f.txt"), "x").unwrap();
        assert!(resolve(&root, "a/b/f.txt").is_some());
        assert!(resolve(&root, "/a/b").is_some());
        assert!(resolve(&root, "../").is_none());
        assert!(resolve(&root, "a/../../etc").is_none());
        assert!(resolve(&root, "missing").is_none());
        std::fs::create_dir_all(root.join(".ssh")).unwrap();
        assert!(resolve(&root, ".ssh").is_none());
        assert!(
            list(&root, "", &[])
                .unwrap()
                .iter()
                .all(|e| e.name != ".ssh")
        );
        assert_eq!(clean_name("../../x.txt").as_deref(), Some("x.txt"));
        assert_eq!(clean_name(".."), None);
        std::fs::write(root.join("a/f.txt"), "x").unwrap();
        assert_eq!(
            free_name(&root.join("a"), "f.txt"),
            root.join("a/f (2).txt")
        );
        let listed = list(&root, "", &[]).unwrap();
        assert_eq!(
            (listed[0].name.as_str(), listed[0].count, listed[0].kinds),
            ("a", 2, 1)
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn five_wrong_codes_make_an_address_wait() {
        let ip = IpAddr::from([10, 9, 8, 7]);
        let mut wrong = Vec::new();
        for _ in 0..5 {
            assert_eq!(code_checks(&mut wrong, ip, "000000", "123456"), Err(403));
        }
        assert_eq!(code_checks(&mut wrong, ip, "123456", "123456"), Err(429));
        assert_eq!(
            code_checks(&mut wrong, IpAddr::from([10, 9, 8, 6]), "123456", "123456"),
            Ok(())
        );
        assert_eq!(code_checks(&mut wrong, ip, "", ""), Err(429));
    }

    #[test]
    fn names_travel_in_a_url_and_back() {
        let name = "rapport final (v2) é&=?.pdf";
        assert_eq!(decode(&encode(name)), name);
        assert_eq!(decode("a%2"), "a%2");
        assert_eq!(kind_of("x.PDF"), "Documents");
    }

    #[test]
    fn a_file_goes_to_a_server_and_comes_back() {
        let root = std::env::temp_dir().join(format!("rxf-serve-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        set_share(Share {
            root: root.clone(),
            code: "424242".into(),
            name: "test".into(),
            email: "t@example.com".into(),
        });
        let port = serve(47_800).unwrap();
        let addr = format!("127.0.0.1:{port}");
        assert_eq!(hello(&addr).unwrap().name, "test");
        assert!(list_remote(&addr, "nope", "").is_err());
        let local = root.with_extension("src.txt");
        std::fs::write(&local, b"hello over http").unwrap();
        std::fs::create_dir_all(root.join("in")).unwrap();
        assert_eq!(
            upload(&addr, "424242", "in", &local, "me@example.com").unwrap(),
            local.file_name().unwrap().to_string_lossy()
        );
        let listed = list_remote(&addr, "424242", "in").unwrap();
        assert_eq!(listed.len(), 1);
        let back = download(&addr, "424242", &listed[0].path, &root.with_extension("dl")).unwrap();
        assert_eq!(std::fs::read(&back).unwrap(), b"hello over http");
        assert!(download(&addr, "424242", "../etc/passwd", &root.with_extension("dl")).is_err());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(root.with_extension("dl"));
        let _ = std::fs::remove_file(&local);
    }

    /// Deux serveurs sur 127.0.0.1 : l'un invite, l'autre répond par la
    /// fonction donnée au lieu d'une notification.
    #[allow(clippy::type_complexity)]
    fn pair_of_nodes(
        base: u16,
        answer: Option<bool>,
        timeout: Duration,
    ) -> (
        String,
        Share,
        u16,
        Arc<Mutex<Vec<Device>>>,
        Arc<Mutex<Vec<String>>>,
    ) {
        let root = std::env::temp_dir().join(format!("rxf-invite-{}-{base}", std::process::id()));
        std::fs::create_dir_all(root.join("docs")).unwrap();
        let paired = Arc::new(Mutex::new(Vec::new()));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (p, a) = (paired.clone(), asked.clone());
        let hooks = Hooks {
            ask: Box::new(move |inv: Invitation| {
                a.lock().unwrap().push(format!("{} {}", inv.name, inv.addr));
                if let Some(yes) = answer {
                    inv.answer.give(yes);
                }
            }),
            settled: Box::new(|_| {}),
            paired: Box::new(move |d| p.lock().unwrap().push(d)),
        };
        let mut b = Node::new(
            Share {
                root: root.clone(),
                code: "222222".into(),
                name: "Tour".into(),
                email: String::new(),
            },
            hooks,
        );
        b.timeout = timeout;
        let b_port = serve_node(base, Arc::new(b)).unwrap();
        let a_share = Share {
            root,
            code: "111111".into(),
            name: "Portable".into(),
            email: "a@example.com".into(),
        };
        let a_port = serve_node(
            base + 30,
            Arc::new(Node::new(
                a_share.clone(),
                Hooks {
                    ask: Box::new(|_| {}),
                    settled: Box::new(|_| {}),
                    paired: Box::new(|_| {}),
                },
            )),
        )
        .unwrap();
        (
            format!("127.0.0.1:{b_port}"),
            a_share,
            a_port,
            paired,
            asked,
        )
    }

    #[test]
    fn an_accepted_invitation_pairs_both_ways() {
        let (b_addr, a_share, a_port, paired, asked) =
            pair_of_nodes(47_830, Some(true), Duration::from_secs(5));
        // Sans invitation acceptée, même le bon code ne fait pas associer.
        let early = format!("/api/paired?name=x&port={a_port}&code=111111");
        let (_s, mut r) = ask(&b_addr, "222222", "POST", &early, 0).unwrap();
        assert_eq!(read_head(&mut r).unwrap().0, 403);
        let got = invite(&b_addr, &a_share, a_port).unwrap();
        assert_eq!(
            (got.name.as_str(), got.code.as_str(), got.addr.as_str()),
            ("Tour", "222222", b_addr.as_str())
        );
        assert_eq!(
            *asked.lock().unwrap(),
            vec![format!("Portable 127.0.0.1:{a_port}")]
        );
        let theirs = paired.lock().unwrap().clone();
        assert_eq!(
            theirs,
            vec![Device {
                name: "Portable".into(),
                addr: format!("127.0.0.1:{a_port}"),
                code: "111111".into(),
                email: "a@example.com".into()
            }]
        );
        // Le code reçu ouvre bien l'autre machine.
        assert!(
            list_remote(&b_addr, &got.code, "")
                .unwrap()
                .iter()
                .any(|e| e.name == "docs")
        );
        // L'acceptation ne sert qu'une fois.
        let (_s, mut r) = ask(&b_addr, "222222", "POST", &early, 0).unwrap();
        assert_eq!(read_head(&mut r).unwrap().0, 403);
    }

    #[test]
    fn a_refused_or_unanswered_invitation_gives_nothing() {
        let (b_addr, a_share, a_port, paired, _) =
            pair_of_nodes(47_840, Some(false), Duration::from_secs(5));
        assert_eq!(
            invite(&b_addr, &a_share, a_port),
            Err("Invitation refusée.".to_string())
        );
        assert!(paired.lock().unwrap().is_empty());
        let (b_addr, a_share, a_port, paired, _) =
            pair_of_nodes(47_850, None, Duration::from_millis(300));
        assert_eq!(
            invite(&b_addr, &a_share, a_port),
            Err("Pas de réponse à l'invitation.".to_string())
        );
        assert!(paired.lock().unwrap().is_empty());
    }

    #[test]
    fn invitations_from_one_address_are_limited() {
        let (b_addr, a_share, a_port, _, asked) =
            pair_of_nodes(47_860, Some(false), Duration::from_secs(5));
        for _ in 0..invite::PER_WINDOW {
            assert!(invite(&b_addr, &a_share, a_port).is_err());
        }
        let refused = invite(&b_addr, &a_share, a_port).unwrap_err();
        assert!(refused.starts_with("Trop d'invitations"), "{refused}");
        assert_eq!(asked.lock().unwrap().len(), invite::PER_WINDOW);
    }
}

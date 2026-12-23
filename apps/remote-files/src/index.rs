//! Every file and folder of the machine, held in memory so a search, the
//! recent files and the space by kind answer in milliseconds instead of
//! walking the disk each time. Built in the background at start, by as
//! many threads as the machine has, and again every few minutes.
//!
//! An entry is 24 bytes plus its name: names live in one buffer, and a
//! path is found by walking up the parents.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Duration;

use crate::net::{Entry, Usage, kind_of};

/// The folders of `/` that are the kernel's, not files: never walked nor served.
pub const VIRTUAL: [&str; 4] = ["proc", "sys", "dev", "run"];

#[derive(Clone, Copy)]
struct Item {
    parent: u32,
    name_at: u32,
    name_len: u16,
    dir: bool,
    /// Seconds since 1970; u32 lasts until 2106.
    modified: u32,
    size: u64,
}

pub struct Index {
    items: Vec<Item>,
    names: String,
    /// The same names lowered, byte for byte where lowering keeps the
    /// length (`É` and `é` do), else ASCII only: what a search compares.
    lower: String,
}

impl Index {
    fn name(&self, i: usize) -> &str {
        let it = self.items[i];
        &self.names[it.name_at as usize..it.name_at as usize + it.name_len as usize]
    }

    fn lower_name(&self, i: usize) -> &str {
        let it = self.items[i];
        &self.lower[it.name_at as usize..it.name_at as usize + it.name_len as usize]
    }

    /// From the root, with `/`.
    fn path(&self, i: usize) -> String {
        let mut parts = Vec::new();
        let mut at = i;
        while at != 0 {
            parts.push(self.name(at));
            at = self.items[at].parent as usize;
        }
        parts.reverse();
        parts.join("/")
    }

    fn entry(&self, i: usize) -> Entry {
        let it = self.items[i];
        Entry {
            name: self.name(i).to_string(),
            path: self.path(i),
            dir: it.dir,
            size: it.size,
            modified: it.modified as u64,
            ..Entry::default()
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Files and folders whose name holds `query`, case ignored: the
    /// name itself first, then names that start with it, then shorter paths.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Entry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let chunk = self.items.len().div_ceil(threads).max(1);
        let mut hits: Vec<u32> = std::thread::scope(|s| {
            let parts: Vec<_> = (0..threads)
                .map(|t| {
                    let q = &q;
                    s.spawn(move || {
                        let (from, to) = (t * chunk, ((t + 1) * chunk).min(self.items.len()));
                        (from.max(1)..to)
                            .filter(|&i| self.lower_name(i).contains(q.as_str()))
                            .map(|i| i as u32)
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|p| p.join().unwrap_or_default())
                .collect()
        });
        let rank = |i: &u32| {
            let name = self.lower_name(*i as usize);
            (
                name != q,
                !name.starts_with(&q),
                self.items[*i as usize].dir,
                name.len(),
            )
        };
        if hits.len() > limit {
            hits.select_nth_unstable_by_key(limit, rank);
            hits.truncate(limit);
        }
        hits.sort_by_key(rank);
        hits.into_iter().map(|i| self.entry(i as usize)).collect()
    }

    /// Whether item `i` is `under`, a path from the root ("" is the root).
    fn is_under(&self, mut i: usize, under: usize) -> bool {
        while i != 0 && i != under {
            i = self.items[i].parent as usize;
        }
        i == under
    }

    /// The item at `path`, from the root.
    fn find(&self, path: &str) -> Option<usize> {
        let mut at = 0;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            at = (1..self.items.len())
                .find(|&i| self.items[i].parent as usize == at && self.name(i) == part)?;
        }
        Some(at)
    }

    /// The files changed last under `under` (a path from the root), newest first.
    pub fn recent(&self, under: &str, limit: usize) -> Vec<Entry> {
        let top = self.find(under).unwrap_or(0);
        let mut files: Vec<u32> = (1..self.items.len() as u32)
            .filter(|&i| !self.items[i as usize].dir && self.is_under(i as usize, top))
            .collect();
        let newest = |i: &u32| std::cmp::Reverse(self.items[*i as usize].modified);
        if files.len() > limit {
            files.select_nth_unstable_by_key(limit, newest);
            files.truncate(limit);
        }
        files.sort_by_key(newest);
        files.into_iter().map(|i| self.entry(i as usize)).collect()
    }

    pub fn usage(&self) -> Vec<Usage> {
        let mut out: Vec<Usage> = Vec::new();
        for i in 1..self.items.len() {
            if self.items[i].dir {
                continue;
            }
            let kind = kind_of(self.lower_name(i));
            match out.iter_mut().find(|u| u.kind == kind) {
                Some(u) => {
                    u.bytes += self.items[i].size;
                    u.files += 1;
                }
                None => out.push(Usage {
                    kind: kind.to_string(),
                    bytes: self.items[i].size,
                    files: 1,
                }),
            }
        }
        out.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        out
    }
}

/// Walk `root` with every core: each thread takes a folder, lists it, and
/// queues the folders it holds. Hidden names, links and the kernel's
/// folders are left out, as the server leaves them out.
pub fn build(root: &Path) -> Index {
    let root_item = Item {
        parent: 0,
        name_at: 0,
        name_len: 0,
        dir: true,
        modified: 0,
        size: 0,
    };
    let out = Mutex::new(Index {
        items: vec![root_item],
        names: String::new(),
        lower: String::new(),
    });
    let queue = Mutex::new(vec![(0u32, root.to_path_buf())]);
    // Folders queued or being read: the walk is over when none is left.
    let pending = AtomicUsize::new(1);
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(2, 16);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let next = queue.lock().unwrap().pop();
                    let Some((parent, dir)) = next else {
                        if pending.load(Ordering::Acquire) == 0 {
                            return;
                        }
                        std::thread::sleep(Duration::from_micros(200));
                        continue;
                    };
                    let mut found: Vec<(String, bool, u64, u32, PathBuf)> = Vec::new();
                    for item in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                        let name = item.file_name().to_string_lossy().to_string();
                        if name.starts_with('.')
                            || name.len() > u16::MAX as usize
                            || (parent == 0 && VIRTUAL.contains(&name.as_str()))
                        {
                            continue;
                        }
                        let Ok(kind) = item.file_type() else { continue };
                        if kind.is_dir() {
                            found.push((name, true, 0, 0, item.path()));
                        } else if kind.is_file() {
                            let (size, modified) = item.metadata().map_or((0, 0), |m| {
                                (
                                    m.len(),
                                    m.modified()
                                        .ok()
                                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                        .map_or(0, |d| d.as_secs() as u32),
                                )
                            });
                            found.push((name, false, size, modified, PathBuf::new()));
                        }
                    }
                    let mut dirs = Vec::new();
                    {
                        let mut ix = out.lock().unwrap();
                        for (name, is_dir, size, modified, path) in found {
                            let at = ix.items.len() as u32;
                            let name_at = ix.names.len() as u32;
                            ix.names.push_str(&name);
                            let lower = name.to_lowercase();
                            if lower.len() == name.len() {
                                ix.lower.push_str(&lower);
                            } else {
                                ix.lower.push_str(&name.to_ascii_lowercase());
                            }
                            ix.items.push(Item {
                                parent,
                                name_at,
                                name_len: name.len() as u16,
                                dir: is_dir,
                                modified,
                                size,
                            });
                            if is_dir {
                                dirs.push((at, path));
                            }
                        }
                    }
                    pending.fetch_add(dirs.len(), Ordering::AcqRel);
                    queue.lock().unwrap().extend(dirs);
                    pending.fetch_sub(1, Ordering::AcqRel);
                }
            });
        }
    });
    out.into_inner().unwrap()
}

fn current() -> &'static RwLock<Option<Arc<Index>>> {
    static INDEX: OnceLock<RwLock<Option<Arc<Index>>>> = OnceLock::new();
    INDEX.get_or_init(|| RwLock::new(None))
}

/// The index, once the first walk is over.
pub fn get() -> Option<Arc<Index>> {
    current().read().unwrap().clone()
}

/// Walk `root` now and every ten minutes, on a thread of its own.
/// shortcut: a file made between two walks is found by browsing, not by
/// search, until the next walk; watch the disk (inotify) if that matters.
pub fn keep(root: PathBuf) {
    std::thread::spawn(move || {
        loop {
            let started = std::time::Instant::now();
            let ix = build(&root);
            if std::env::var_os("RXFILES_INDEX_LOG").is_some() {
                eprintln!(
                    "remote-files: {} entries indexed in {:?}",
                    ix.len(),
                    started.elapsed()
                );
            }
            *current().write().unwrap() = Some(Arc::new(ix));
            std::thread::sleep(Duration::from_secs(600));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_finds_names_and_skips_hidden_ones() {
        let root = std::env::temp_dir().join(format!("rxf-index-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Photos/Été")).unwrap();
        std::fs::create_dir_all(root.join(".secret")).unwrap();
        std::fs::write(root.join("Photos/Été/Plage.JPG"), "1234").unwrap();
        std::fs::write(root.join("Photos/plage-2.png"), "12").unwrap();
        std::fs::write(root.join(".secret/plage.txt"), "x").unwrap();
        std::fs::write(root.join("notes.md"), "abc").unwrap();
        let ix = build(&root);
        let found = ix.search("PLAGE", 10);
        assert_eq!(
            found.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
            ["Photos/Été/Plage.JPG", "Photos/plage-2.png"]
        );
        assert_eq!(found[0].size, 4);
        assert_eq!(ix.search("été", 10)[0].dir, true);
        assert_eq!(ix.recent("", 10).len(), 3);
        assert_eq!(ix.recent("Photos", 10).len(), 2);
        let images = ix.usage().into_iter().find(|u| u.kind == "Images").unwrap();
        assert_eq!((images.bytes, images.files), (6, 2));
        std::fs::remove_dir_all(&root).unwrap();
    }
}

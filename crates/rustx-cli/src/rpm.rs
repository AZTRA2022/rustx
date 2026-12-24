//! An RPM package, written here, for the same reason as the [`crate::deb`]:
//! `rpmbuild` is not on a Debian machine nor on a Windows one.
//!
//! The format (RPM v4, what every Fedora, RHEL and openSUSE reads):
//!
//! | | |
//! |---|---|
//! | lead | 96 bytes, kept for `file(1)` and nothing else |
//! | signature header | the size and the SHA-256 of what follows |
//! | header | the tags: name, version, the files, what it requires |
//! | payload | a gzip'd `cpio` (newc) of the files, names starting `./` |
//!
//! A header is an index of `(tag, type, offset, count)` entries and a
//! store of their values, each aligned to its type. The first entry is a
//! "region" that says how many entries the header was signed with.
//!
//! What is deliberately not here: an MD5 and a SHA-1, which rpm 4.14 and
//! later do not need when the SHA-256 digests are present; a GPG
//! signature, which is a key the developer holds and `rpmsign --addsign`
//! adds afterwards; and scriptlets, for the reason the `.deb` has none.
//!
//! Reference: <https://rpm-software-management.github.io/rpm/manual/format_v4.html>.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::deb::{Entry, Source};

/// What the package says about itself (`rpm -qi`).
#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub summary: String,
    pub license: String,
    pub packager: String,
    /// `x86_64`, `aarch64`: RPM's names, which are Rust's.
    pub architecture: String,
    /// Shared libraries, by the name the loader asks for.
    pub requires: Vec<String>,
    pub files: Vec<Entry>,
}

/// What the native engine links, as rpm names it: every distribution's
/// package that ships `libfontconfig.so.1` provides this, whatever the
/// package is called there. The display server's library is loaded at
/// run time and both are possible, so neither is required.
pub fn needs_of(binary: &Path) -> Vec<String> {
    let mut names = vec![
        "libc.so.6",
        "libgcc_s.so.1",
        "libfontconfig.so.1",
        "libxkbcommon.so.0",
        "libasound.so.2",
    ];
    let links_gstreamer = std::fs::read(binary)
        .map(|bytes| bytes.windows(16).any(|w| w == b"libgstreamer-1.0"))
        .unwrap_or(false);
    if links_gstreamer {
        names.push("libgstreamer-1.0.so.0");
    }
    let bits = if cfg!(target_pointer_width = "64") {
        "()(64bit)"
    } else {
        ""
    };
    names
        .into_iter()
        .map(|name| format!("{name}{bits}"))
        .collect()
}

/// `1.2.0-rc1` is `1.2.0~rc1` to rpm: a `-` separates the release, and a
/// `~` sorts before the release it precedes, as semver's pre-release does.
pub fn version_of(version: &str) -> String {
    version.replace('-', "~")
}

const LEAD: usize = 96;

// Types.
const INT16: u32 = 3;
const INT32: u32 = 4;
const STRING: u32 = 6;
const BIN: u32 = 7;
const STRING_ARRAY: u32 = 8;
const I18NSTRING: u32 = 9;

/// Write `<name>-<version>-1.<arch>.rpm` into `into`.
pub fn write(package: &Package, into: &Path) -> Result<PathBuf, String> {
    let version = version_of(&package.version);
    let file = into.join(format!(
        "{}-{version}-1.{}.rpm",
        package.name, package.architecture
    ));
    let bytes = bytes_of(package)?;
    std::fs::write(&file, bytes)
        .map_err(|error| format!("{} could not be written ({error}).", file.display()))?;
    Ok(file)
}

/// One file of the payload, with what the header says about it.
struct Item {
    path: String,
    mode: u32,
    bytes: Vec<u8>,
    link: String,
}

fn items(package: &Package) -> Result<Vec<Item>, String> {
    let mut items: Vec<Item> = Vec::new();
    // The directories the package makes are its own (so they go on
    // removal); `/usr`, `/opt` and the other shared ones are not.
    let mut folders: Vec<String> = Vec::new();
    for entry in &package.files {
        let mut walked = String::new();
        let pieces: Vec<&str> = entry.path.trim_matches('/').split('/').collect();
        for piece in &pieces[..pieces.len().saturating_sub(1)] {
            walked.push('/');
            walked.push_str(piece);
            if walked.split('/').any(|it| it == package.name) && !folders.contains(&walked) {
                folders.push(walked.clone());
            }
        }
    }
    for folder in folders {
        items.push(Item {
            path: folder,
            mode: 0o040755,
            bytes: Vec::new(),
            link: String::new(),
        });
    }
    for entry in &package.files {
        let (mode, bytes, link) = match &entry.from {
            Source::File(path) => (
                0o100000 | entry.mode,
                std::fs::read(path)
                    .map_err(|error| format!("{} could not be read ({error}).", path.display()))?,
                String::new(),
            ),
            Source::Text(text) => (
                0o100000 | entry.mode,
                text.as_bytes().to_vec(),
                String::new(),
            ),
            Source::Link(to) => (0o120777, to.as_bytes().to_vec(), to.clone()),
        };
        items.push(Item {
            path: entry.path.clone(),
            mode,
            bytes,
            link,
        });
    }
    items.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(items)
}

fn bytes_of(package: &Package) -> Result<Vec<u8>, String> {
    let items = items(package)?;

    let cpio = cpio(&items);
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(9));
    gzip.write_all(&cpio)
        .map_err(|error| format!("the package could not be compressed ({error})."))?;
    let payload = gzip
        .finish()
        .map_err(|error| format!("the package could not be compressed ({error})."))?;

    let header = main_header(package, &items, &payload);

    let mut signature = Header::default();
    signature.string(273, &rustx_os::digest::sha256_hex(&header));
    signature.int32(1000, &[(header.len() + payload.len()) as u32]);
    signature.int32(1007, &[cpio.len() as u32]);
    let signature = signature.bytes(62);

    let mut out = lead(package);
    out.extend_from_slice(&signature);
    // The signature is padded to eight bytes, the header is not.
    while !out.len().is_multiple_of(8) {
        out.push(0);
    }
    out.extend_from_slice(&header);
    out.extend_from_slice(&payload);
    Ok(out)
}

fn lead(package: &Package) -> Vec<u8> {
    let mut lead = vec![0u8; LEAD];
    lead[0..4].copy_from_slice(&[0xed, 0xab, 0xee, 0xdb]);
    lead[4] = 3;
    // Type 0 is a binary package; architecture 1 is what rpmbuild writes
    // for x86, and rpm reads the header's own `Arch`, not this.
    lead[8..10].copy_from_slice(&1u16.to_be_bytes());
    let name = format!("{}-{}-1", package.name, version_of(&package.version));
    let taken = name.len().min(65);
    lead[10..10 + taken].copy_from_slice(&name.as_bytes()[..taken]);
    // Linux, and a signature in a header of its own.
    lead[76..78].copy_from_slice(&1u16.to_be_bytes());
    lead[78..80].copy_from_slice(&5u16.to_be_bytes());
    lead
}

fn main_header(package: &Package, items: &[Item], payload: &[u8]) -> Vec<u8> {
    let version = version_of(&package.version);
    let mut header = Header::default();
    header.strings(100, &["C"]);
    header.string(1000, &package.name);
    header.string(1001, &version);
    header.string(1002, "1");
    header.i18n(1004, &package.summary);
    header.i18n(1005, &package.summary);
    header.int32(1006, &[0]);
    header.string(1007, "rustx");
    let size: usize = items.iter().map(|item| item.bytes.len()).sum();
    header.int32(1009, &[size as u32]);
    header.string(1014, &package.license);
    header.string(1015, &package.packager);
    header.i18n(1016, "Applications/Productivity");
    header.string(1021, "linux");
    header.string(1022, &package.architecture);

    let count = items.len();
    let sizes: Vec<u32> = items.iter().map(|item| item.bytes.len() as u32).collect();
    let modes: Vec<u16> = items.iter().map(|item| item.mode as u16).collect();
    let digests: Vec<String> = items
        .iter()
        .map(|item| match item.mode & 0o170000 {
            0o100000 => rustx_os::digest::sha256_hex(&item.bytes),
            _ => String::new(),
        })
        .collect();
    let links: Vec<&str> = items.iter().map(|item| item.link.as_str()).collect();
    let roots = vec!["root"; count];
    let empties = vec![""; count];
    header.int32(1028, &sizes);
    header.int16(1030, &modes);
    header.int16(1033, &vec![0; count]);
    header.int32(1034, &vec![0; count]);
    header.strings(
        1035,
        &digests.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    header.strings(1036, &links);
    header.int32(1037, &vec![0; count]);
    header.strings(1039, &roots);
    header.strings(1040, &roots);
    // A binary package is one that names its source package.
    header.string(1044, &format!("{}-{version}-1.src.rpm", package.name));

    let provided = format!("{version}-1");
    header.strings(1047, &[package.name.as_str()]);

    let mut requires: Vec<(String, u32, String)> = [
        ("rpmlib(CompressedFileNames)", "3.0.4-1"),
        ("rpmlib(FileDigests)", "4.6.0-1"),
        ("rpmlib(PayloadFilesHavePrefix)", "4.0-1"),
    ]
    .iter()
    // LESS | EQUAL | RPMLIB
    .map(|(name, at)| (name.to_string(), 0x0100_000a, at.to_string()))
    .collect();
    requires.extend(
        package
            .requires
            .iter()
            .map(|name| (name.clone(), 0, String::new())),
    );
    requires.sort();
    header.int32(1048, &requires.iter().map(|it| it.1).collect::<Vec<_>>());
    header.strings(
        1049,
        &requires.iter().map(|it| it.0.as_str()).collect::<Vec<_>>(),
    );
    header.strings(
        1050,
        &requires.iter().map(|it| it.2.as_str()).collect::<Vec<_>>(),
    );
    header.int32(1095, &vec![1; count]);
    header.int32(1096, &(1..=count as u32).collect::<Vec<_>>());
    header.strings(1097, &empties);
    header.int32(1112, &[8]);
    header.strings(1113, &[provided.as_str()]);

    // Paths are a folder list and, per file, a basename and an index.
    let mut folders: Vec<String> = Vec::new();
    let mut indexes = Vec::with_capacity(count);
    let mut bases = Vec::with_capacity(count);
    for item in items {
        let cut = item.path.rfind('/').unwrap_or(0) + 1;
        let (folder, base) = item.path.split_at(cut);
        let at = match folders.iter().position(|it| it == folder) {
            Some(at) => at,
            None => {
                folders.push(folder.to_string());
                folders.len() - 1
            }
        };
        indexes.push(at as u32);
        bases.push(base);
    }
    header.int32(1116, &indexes);
    header.strings(1117, &bases);
    header.strings(
        1118,
        &folders.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    header.string(1124, "cpio");
    header.string(1125, "gzip");
    header.string(1126, "9");
    // SHA-256 for the file digests and for the payload's.
    header.int32(5011, &[8]);
    header.strings(5092, &[rustx_os::digest::sha256_hex(payload).as_str()]);
    header.int32(5093, &[8]);
    header.bytes(63)
}

/// The payload: a `cpio` in the "new ASCII" format, a 110-byte header
/// of hexadecimal fields per file, the name and the bytes each padded to
/// four.
fn cpio(items: &[Item]) -> Vec<u8> {
    let mut out = Vec::new();
    let put = |out: &mut Vec<u8>, inode: usize, mode: u32, name: &str, bytes: &[u8]| {
        let links = if mode & 0o170000 == 0o040000 { 2 } else { 1 };
        out.extend_from_slice(
            format!(
                "070701{inode:08x}{mode:08x}{:08x}{:08x}{links:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
                0,
                0,
                0,
                bytes.len(),
                0,
                0,
                0,
                0,
                name.len() + 1,
                0
            )
            .as_bytes(),
        );
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        out.extend_from_slice(bytes);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    };
    for (at, item) in items.iter().enumerate() {
        put(
            &mut out,
            at + 1,
            item.mode,
            &format!(".{}", item.path),
            &item.bytes,
        );
    }
    put(&mut out, 0, 0, "TRAILER!!!", &[]);
    out
}

/// A header being written: the index entries and the store they point
/// into, in the order they were added, which is ascending tag order.
#[derive(Default)]
struct Header {
    index: Vec<[u32; 4]>,
    store: Vec<u8>,
}

impl Header {
    fn entry(&mut self, tag: u32, kind: u32, align: usize, count: usize, value: &[u8]) {
        debug_assert!(self.index.last().is_none_or(|last| last[0] < tag));
        while !self.store.len().is_multiple_of(align) {
            self.store.push(0);
        }
        self.index
            .push([tag, kind, self.store.len() as u32, count as u32]);
        self.store.extend_from_slice(value);
    }

    fn string(&mut self, tag: u32, text: &str) {
        let mut value = text.as_bytes().to_vec();
        value.push(0);
        self.entry(tag, STRING, 1, 1, &value);
    }

    fn i18n(&mut self, tag: u32, text: &str) {
        let mut value = text.as_bytes().to_vec();
        value.push(0);
        self.entry(tag, I18NSTRING, 1, 1, &value);
    }

    fn strings(&mut self, tag: u32, texts: &[&str]) {
        let mut value = Vec::new();
        for text in texts {
            value.extend_from_slice(text.as_bytes());
            value.push(0);
        }
        self.entry(tag, STRING_ARRAY, 1, texts.len(), &value);
    }

    fn int32(&mut self, tag: u32, numbers: &[u32]) {
        let value: Vec<u8> = numbers.iter().flat_map(|n| n.to_be_bytes()).collect();
        self.entry(tag, INT32, 4, numbers.len(), &value);
    }

    fn int16(&mut self, tag: u32, numbers: &[u16]) {
        let value: Vec<u8> = numbers.iter().flat_map(|n| n.to_be_bytes()).collect();
        self.entry(tag, INT16, 2, numbers.len(), &value);
    }

    /// The header as stored: magic, the two counts, the index with the
    /// region entry first, then the store with the region's trailer last.
    fn bytes(mut self, region: u32) -> Vec<u8> {
        let entries = self.index.len() as u32 + 1;
        let trailer_at = self.store.len() as u32;
        self.store.extend_from_slice(&region.to_be_bytes());
        self.store.extend_from_slice(&BIN.to_be_bytes());
        self.store
            .extend_from_slice(&(-((entries * 16) as i32)).to_be_bytes());
        self.store.extend_from_slice(&16u32.to_be_bytes());

        let mut out = vec![0x8e, 0xad, 0xe8, 0x01, 0, 0, 0, 0];
        out.extend_from_slice(&entries.to_be_bytes());
        out.extend_from_slice(&(self.store.len() as u32).to_be_bytes());
        for field in [region, BIN, trailer_at, 16] {
            out.extend_from_slice(&field.to_be_bytes());
        }
        for entry in &self.index {
            for field in entry {
                out.extend_from_slice(&field.to_be_bytes());
            }
        }
        out.extend_from_slice(&self.store);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Package {
        Package {
            name: "my-app".to_string(),
            version: "1.2.3-rc1".to_string(),
            summary: "Does things".to_string(),
            license: "MIT".to_string(),
            packager: "Someone <someone@example.test>".to_string(),
            architecture: "x86_64".to_string(),
            requires: vec!["libc.so.6()(64bit)".to_string()],
            files: vec![
                Entry {
                    path: "/opt/my-app/my-app".to_string(),
                    from: Source::Text("#!/bin/sh\necho hi\n".to_string()),
                    mode: 0o755,
                },
                Entry {
                    path: "/opt/my-app/assets/a.css".to_string(),
                    from: Source::Text("a{}".to_string()),
                    mode: 0o644,
                },
                Entry {
                    path: "/usr/bin/my-app".to_string(),
                    from: Source::Link("/opt/my-app/my-app".to_string()),
                    mode: 0o777,
                },
            ],
        }
    }

    #[test]
    fn a_pre_release_sorts_before_its_release() {
        assert_eq!(version_of("1.2.0-rc1"), "1.2.0~rc1");
        assert_eq!(version_of("1.2.0"), "1.2.0");
    }

    #[test]
    fn the_package_owns_its_folders_and_not_the_shared_ones() {
        let paths: Vec<String> = items(&sample())
            .expect("items")
            .into_iter()
            .map(|item| item.path)
            .collect();
        assert!(paths.contains(&"/opt/my-app".to_string()), "{paths:?}");
        assert!(
            paths.contains(&"/opt/my-app/assets".to_string()),
            "{paths:?}"
        );
        assert!(
            !paths
                .iter()
                .any(|path| path == "/opt" || path == "/usr/bin")
        );
    }

    #[test]
    fn the_signature_says_the_size_and_the_digest_of_what_follows() {
        let bytes = bytes_of(&sample()).expect("a package");
        assert_eq!(&bytes[0..4], &[0xed, 0xab, 0xee, 0xdb]);
        assert_eq!(&bytes[LEAD..LEAD + 4], &[0x8e, 0xad, 0xe8, 0x01]);
        let word = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let (entries, store) = (word(LEAD + 8), word(LEAD + 12));
        let mut header_at = LEAD + 16 + entries * 16 + store;
        header_at += (8 - header_at % 8) % 8;
        assert_eq!(&bytes[header_at..header_at + 4], &[0x8e, 0xad, 0xe8, 0x01]);
        // The region, the SHA-256, then SIZE: everything after the signature.
        let size_at = LEAD + 16 + 32;
        assert_eq!(word(size_at), 1000);
        let value = word(LEAD + 16 + entries * 16 + word(size_at + 8));
        assert_eq!(value, bytes.len() - header_at);
    }

    #[test]
    fn every_value_is_aligned_to_its_type() {
        let mut header = Header::default();
        header.string(100, "abc");
        header.int32(200, &[7]);
        header.int16(300, &[1]);
        header.string(400, "x");
        header.int32(500, &[9]);
        for [_, kind, at, _] in &header.index {
            match *kind {
                INT32 => assert_eq!(at % 4, 0),
                INT16 => assert_eq!(at % 2, 0),
                _ => {}
            }
        }
    }
}

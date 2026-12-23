//! A crate whose source is the pages, for `rust-analyzer` to read.
//!
//! The pages of an application are generated Rust, and the application
//! includes them — but from inside the expansion of `#[rustx::main]`,
//! which means `rust-analyzer` has no file to attach them to: a hover on
//! a page came back empty, every time, however long one waited. Proved
//! by hand: the very same file, included from ordinary source, answers.
//!
//! So the server writes that ordinary source. A tiny crate in the
//! application's own `target/`, whose `lib.rs` includes the pages the
//! build already generated and whose dependencies are the
//! application's — so a page has the vocabulary it has when it is
//! compiled. `rust-analyzer` is told about it as a linked project, and
//! from then on a page is source like any other.
//!
//! Nothing here is ever compiled by the build: it is a crate that exists
//! to be read.

use std::path::{Path, PathBuf};

/// Make sure the application at `manifest` has its reading crate, and
/// say where its manifest is.
///
/// Rewritten every time: it costs two small files, and an application
/// that gained a dependency since the last time would otherwise have a
/// page that cannot see it.
pub fn written_for(manifest: &Path) -> Option<PathBuf> {
    let pages = rustx_compiler::build::generated_directory(manifest);
    if !pages.join(rustx_compiler::build::PAGES).is_file() {
        // The application has never been built, so there are no pages
        // to read. Mistakes are still underlined; completion starts at
        // the first build.
        return None;
    }

    // The crate is rooted at the pages themselves, and that is the
    // whole trick: `rust-analyzer` loads a crate's own directory, and
    // an `include!` pointing outside it is never read. A crate beside
    // the pages answered nothing, however long one waited; this one
    // answers in seconds.
    let theirs = std::fs::read_to_string(manifest.join("Cargo.toml")).ok()?;
    std::fs::write(pages.join("Cargo.toml"), manifest_for(&theirs, manifest)).ok()?;
    let linked = sources_linked(manifest, &pages);
    scoped(&pages);
    std::fs::write(pages.join(LIBRARY), library_for(manifest, &pages, linked)).ok()?;

    Some(pages.join("Cargo.toml"))
}

/// The reading crate's source file, beside the pages it includes.
const LIBRARY: &str = "editor.rs";

/// The reading crate's manifest: the application's dependencies, and an
/// empty `[workspace]` so cargo reads it on its own rather than as a
/// member of the workspace it sits inside.
fn manifest_for(theirs: &str, manifest: &Path) -> String {
    let mut text = format!(
        "# Written by rustx-lsp so that an editor can read the pages of\n\
         # this application. Nobody builds it, nobody edits it.\n\
         [package]\n\
         name = \"rustx-editor\"\n\
         version = \"0.0.0\"\n\
         edition = \"2024\"\n\
         publish = false\n\n\
         [workspace]\n\n\
         [lib]\n\
         name = \"rustx_editor\"\n\
         path = \"{LIBRARY}\"\n\n",
    );
    text.push_str(&dependencies_of(theirs, manifest));
    text
}

/// The application's `[dependencies]`, with every path made absolute.
///
/// Absolute because the reading crate sits under the application.s
/// `target/`, so `../../crates/rustx` would point at nothing from
/// there — and a dependency that does not resolve is a page with no
/// vocabulary at all.
fn dependencies_of(theirs: &str, manifest: &Path) -> String {
    let mut out = String::from("[dependencies]\n");
    let mut inside = false;
    for line in theirs.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            inside = trimmed == "[dependencies]";
            continue;
        }
        if !inside || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        out.push_str(&absolute_paths_in(line, manifest));
        out.push('\n');
    }
    // A page always has `rustx` in its vocabulary, even in an
    // application whose manifest does not say so in so many words.
    if !out.contains("rustx ") && !out.contains("rustx=") {
        out.push_str("rustx = { path = \"../../../../crates/rustx\" }\n");
    }
    out
}

fn absolute_paths_in(line: &str, manifest: &Path) -> String {
    let Some(at) = line.find("path = \"") else {
        return line.to_string();
    };
    let from = at + "path = \"".len();
    let Some(length) = line[from..].find('"') else {
        return line.to_string();
    };
    let written = &line[from..from + length];
    // `workspace = true` and a version are left as they are; a relative
    // path is the only thing that moves.
    let absolute = manifest.join(written);
    let absolute = std::fs::canonicalize(&absolute).unwrap_or(absolute);
    let absolute = absolute
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    format!("{}{}{}", &line[..from], absolute, &line[from + length..])
}

/// What `#[rustx::main]` puts in scope for a page, as the reading crate
/// must say it too: a page written against a name the reading crate does
/// not have is a page whose every type is `{unknown}`, and a page of
/// unknown types has no members, no definitions and no completion beyond
/// the keywords of the language. `the_vocabulary_is_the_macros` keeps the
/// two lists the same.
pub const VOCABULARY: &str = "pub use rustx::Element;
pub use rustx::state::with_key;
pub use rustx::{rustx_dom, rustx_engine};
pub use rustx::tokio;
";

/// Make the application's `src/` reachable from inside the reading crate,
/// and say whether it is.
///
/// `rust-analyzer` reads the files of the directories a crate sits in and
/// nothing else, so `mod ffmpeg;` pointing at `<app>/src/ffmpeg.rs` is an
/// unresolved module however the path is written. A directory link puts
/// the real files — not copies, so an edit is seen at once — under the
/// crate's own root. A junction on Windows, because a symlink there needs
/// a privilege a developer does not have.
fn sources_linked(manifest: &Path, pages: &Path) -> bool {
    let link = pages.join("src");
    let target = manifest.join("src");
    if !target.is_dir() {
        return false;
    }
    if link.is_dir() {
        return true;
    }
    // A link left by an application that has since moved points at
    // nothing, and `is_dir` says so: it goes, and is made again.
    let _ = std::fs::remove_dir(&link);
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(&target, &link).is_ok()
    }
}

/// What a page needs at its end to have the scope the build gives it.
///
/// At the end and not the beginning, so that no line and no column of the
/// page moves.
pub const SCOPE: &str = "\nuse super::*;\n";

/// The top-level `use` statements of the application's entry file, each
/// one made `pub` so that the reading crate can re-export it.
///
/// shortcut: found by their line starting in column 0, as `modules_of`
/// finds `mod`; upgrade when a `use` is written after other code on its
/// line. Private functions of the entry file are not carried over.
fn uses_of(manifest: &Path) -> String {
    let mut out = String::new();
    for entry in ["src/main.rs", "src/lib.rs"] {
        let Ok(source) = std::fs::read_to_string(manifest.join(entry)) else {
            continue;
        };
        let mut open = false;
        for line in source.lines() {
            let starts = line.starts_with("use ") || line.starts_with("pub use ");
            if !open && !starts {
                continue;
            }
            let text = if open {
                line.to_string()
            } else {
                let line = line.strip_prefix("pub ").unwrap_or(line);
                line.replacen("use self::", "use super::", 1)
                    .replacen("use ", "pub use ", 1)
            };
            open = !line.trim_end().ends_with(';');
            out.push_str("    ");
            out.push_str(&text);
            out.push('\n');
        }
    }
    out
}

/// Give every page of the application the scope it is compiled with, not
/// only the ones the editor has opened: the reading crate reads all of
/// them.
fn scoped(pages: &Path) {
    let listed =
        std::fs::read_to_string(pages.join(rustx_compiler::build::PAGES)).unwrap_or_default();
    for (at, found) in listed.match_indices("include!(\"") {
        let rest = &listed[at + found.len()..];
        let Some(end) = rest.find("\")") else {
            continue;
        };
        let file = pages.join(&rest[..end]);
        if let Ok(text) = std::fs::read_to_string(&file)
            && !text.ends_with(SCOPE)
        {
            let _ = std::fs::write(&file, format!("{text}{SCOPE}"));
        }
    }
}

/// The reading crate's only source file.
///
/// The same vocabulary the attribute macro gives a page — `Element` and
/// `with_key` in scope, `rustx_dom`, `rustx_engine` and `tokio`, the lints
/// the generated shape trips turned off — then the application's own
/// modules, which a page reaches by name, and then the pages themselves.
fn library_for(manifest: &Path, pages: &Path, linked: bool) -> String {
    let mut text = String::from(
        "// Written by rustx-lsp so that an editor can read the pages of\n\
         // this application. Nobody builds it, nobody edits it.\n\
         #![allow(non_snake_case, unused, clippy::all)]\n\n",
    );
    text.push_str(VOCABULARY);
    // What the application's entry file imports, which a page sees through
    // `use super::*`. As `pub use` inside a module of their own and
    // re-exported by glob, so that a name the vocabulary above already
    // gives is shadowed by it instead of being declared twice.
    let uses = uses_of(manifest);
    if !uses.is_empty() {
        text.push_str("mod application_uses {\n");
        text.push_str(&uses);
        text.push_str("}\n#[allow(unused_imports)]\npub use application_uses::*;\n");
    }
    if linked {
        // An inline module over `src/`: a module's own children are then
        // looked for where rustc looks for them, `ffmpeg/inner.rs` under
        // `ffmpeg.rs` included.
        let modules: Vec<String> = rustx_compiler::build::modules_of(manifest)
            .into_iter()
            .filter(|module| {
                manifest.join(format!("src/{module}.rs")).is_file()
                    || manifest.join(format!("src/{module}/mod.rs")).is_file()
            })
            .collect();
        if !modules.is_empty() {
            text.push_str("#[path = \"src\"]\nmod application {\n");
            for module in &modules {
                text.push_str(&format!("    pub mod {module};\n"));
            }
            text.push_str("}\n#[allow(unused_imports)]\npub use application::*;\n");
        }
    }
    if let Some(items) = entry_items(manifest) {
        let _ = std::fs::write(pages.join(ENTRY), items);
        text.push_str(&format!("include!(\"{ENTRY}\");\n"));
    }
    text.push_str(&pages_as_modules(pages));
    text
}

/// Where the entry file's items are written for the reading crate.
pub const ENTRY: &str = "entry.rs";

/// The application's `src/main.rs` as items of the reading crate's root,
/// which is where a page finds them through `use super::*`: its
/// functions, private ones too — `size_label`, `ask_list` — and its
/// types. Without them every call a page makes to its own Rust was
/// `{unknown}`, and nothing in the markup had a hover or a definition.
///
/// Every line stays on its number, so a definition found here is the
/// same line of `src/main.rs`. Blanked: `mod x;` (the modules are
/// reached through `application`), `#[rustx::main]` (it would include
/// the pages a second time), and what only a crate's first lines may
/// say (`#![…]`, `//!`), which an `include!` cannot hold.
pub fn entry_items(manifest: &Path) -> Option<String> {
    let source = std::fs::read_to_string(manifest.join("src/main.rs")).ok()?;
    let mut out = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        let (body, end) = match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (line, ""),
        };
        let trimmed = body.trim();
        let declared = (trimmed.starts_with("mod ") || trimmed.starts_with("pub mod "))
            && trimmed.ends_with(';');
        if declared || trimmed == "#[rustx::main]" || trimmed.starts_with("#![") {
            out.push_str(end);
        } else if let Some(at) = body.find("//!").filter(|_| trimmed.starts_with("//!")) {
            out.push_str(&format!("{}// {}{end}", &body[..at], &body[at + 3..]));
        } else {
            out.push_str(line);
        }
    }
    Some(out)
}

/// Each page as a module of its own, by path — and not `include!`d.
///
/// `rust-analyzer` completes after a dot by completing a copy of the file
/// with a placeholder typed in, and a file that only exists as the
/// expansion of an `include!` has no copy to complete: hovers and
/// definitions answered, `names::` answered, and `value.` answered
/// nothing at all, which is every method, every field and every prop. A
/// module file is a file like any other. The page opens on
/// `use super::*;` at its end, written by the shadow, so that it has the
/// scope the build gives it.
///
/// Falls back to the build's own `pages.rs` when it names no page file.
fn pages_as_modules(pages: &Path) -> String {
    let listed =
        std::fs::read_to_string(pages.join(rustx_compiler::build::PAGES)).unwrap_or_default();
    let files: Vec<&str> = listed
        .match_indices("include!(\"")
        .filter_map(|(at, found)| {
            let rest = &listed[at + found.len()..];
            rest.find("\")").map(|end| &rest[..end])
        })
        .filter(|file| file.ends_with(".rs"))
        .collect();
    if files.is_empty() {
        return format!("include!(\"{}\");\n", rustx_compiler::build::PAGES);
    }
    files
        .iter()
        .enumerate()
        .map(|(number, file)| format!("#[path = \"{file}\"]\npub mod page_{number};\n"))
        .collect()
}

/// Every application under `root` that has pages, each with its reading
/// crate written and its manifest named.
///
/// All of them at once, at the handshake, because `rust-analyzer` is
/// told which projects to load when it starts and a project named later
/// means a workspace reloaded under the developer's hands.
///
/// The walk is shallow and skips what cannot hold an application —
/// `target`, `node_modules`, anything hidden — so opening an editor on a
/// large repository does not become a directory crawl.
pub fn for_workspace(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(root, 0, &mut found);
    found
}

fn walk(directory: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth > 3 {
        return;
    }
    if directory.join("Cargo.toml").is_file()
        && directory.join("app").is_dir()
        && let Some(manifest) = written_for(directory)
    {
        found.push(manifest);
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let skip = path
            .file_name()
            .map(|name| {
                let name = name.to_string_lossy();
                name.starts_with('.') || name == "target" || name == "node_modules"
            })
            .unwrap_or(true);
        if !skip && path.is_dir() {
            walk(&path, depth + 1, found);
        }
    }
}

/// The application a file belongs to: the nearest directory above it
/// that holds both a `Cargo.toml` and an `app/`.
pub fn application_of(page: &Path) -> Option<PathBuf> {
    let mut directory = page.parent();
    while let Some(here) = directory {
        if here.join("Cargo.toml").is_file() && here.join("app").is_dir() {
            return Some(here.to_path_buf());
        }
        directory = here.parent();
    }
    None
}

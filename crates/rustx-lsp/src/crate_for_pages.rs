//! A crate whose source is the pages, for `rust-analyzer` to read.
//!
//! The pages of an application are generated Rust, and the application
//! includes them — but from inside the expansion of `#[rustx::main]`,
//! which means `rust-analyzer` has no file to attach them to: a hover on
//! a page came back empty, every time, however long one waited. Proved
//! by hand: the very same file, included from ordinary source, answers.
//!
//! So the server writes that ordinary source. A tiny crate in the
//! application's own `target/rustx-editor/`, holding copies of the pages
//! the build generated and a `lib.rs` that includes them, with the
//! application's dependencies — so a page has the vocabulary it has when
//! it is compiled. `rust-analyzer` is told about it as a linked project,
//! and from then on a page is source like any other.
//!
//! Copies, and not the build's own files in `target/rustx-pages/`: the
//! editor writes every unsaved keystroke into its shadow of a page, and
//! a shadow written where `#[rustx::main]` reads made cargo rebuild after
//! every edit, or built the binary from text nobody had saved.
//!
//! Nothing here is ever compiled by the build: it is a crate that exists
//! to be read.

use std::path::{Path, PathBuf};

/// Where the reading crate of the application at `manifest` lives.
///
/// Beside the build's pages and never among them: see the module's note.
pub fn directory_for(manifest: &Path) -> PathBuf {
    manifest.join("target").join("rustx-editor")
}

/// Make sure the application at `manifest` has its reading crate, and
/// say where its manifest is.
///
/// Rewritten every time: it costs a few small files, and an application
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
    let editor = directory_for(manifest);
    std::fs::create_dir_all(&editor).ok()?;
    let theirs = std::fs::read_to_string(manifest.join("Cargo.toml")).ok()?;
    std::fs::write(editor.join("Cargo.toml"), manifest_for(&theirs, manifest)).ok()?;
    let linked = sources_linked(manifest, &editor);
    copied(&pages, &editor);
    std::fs::write(editor.join(LIBRARY), library_for(manifest, &editor, linked)).ok()?;

    Some(editor.join("Cargo.toml"))
}

/// Where `rust-analyzer` builds what it checks, shared by every
/// application.
///
/// Each reading crate is a workspace of its own, so left to itself
/// `rust-analyzer` built every dependency again under each one: about
/// 0.9 GB per application opened, measured. One directory in the user's
/// cache instead; cargo tells the applications' dependencies apart by
/// their hashes, as it does in any shared target directory.
pub fn shared_target() -> Option<PathBuf> {
    if let Some(chosen) = std::env::var_os("RUSTX_ANALYZER_TARGET") {
        return Some(PathBuf::from(chosen));
    }
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Caches"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
    }?;
    Some(base.join("rustx").join("analyzer-target"))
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

/// The application's dependencies, with every path made absolute.
///
/// Absolute because the reading crate sits under the application's
/// `target/`, so `../../crates/rustx` would point at nothing from
/// there — and a dependency that does not resolve is a page with no
/// vocabulary at all.
///
/// All of them, as cargo reads them: `[dependencies]`, the table form
/// `[dependencies.foo]`, the `[target.'cfg(…)'.dependencies]` sections
/// (`libc` in `remote-files` was lost, and every type of it was
/// `{unknown}`), and `foo.workspace = true`, resolved against the
/// workspace that declares it — the reading crate is a workspace of its
/// own, and an inherited dependency there is a manifest cargo refuses.
/// `optional` is dropped: the reading crate has no features to turn one
/// on, and a page reads the crate either way.
fn dependencies_of(theirs: &str, manifest: &Path) -> String {
    let Ok(table) = theirs.parse::<toml::Table>() else {
        // Not a manifest cargo would read either; the page keeps
        // `rustx` at least.
        return format!("[dependencies]\n{RUSTX}\n");
    };
    let inherited = workspace_dependencies(manifest);
    let resolve = |dependencies: Option<&toml::Value>| -> toml::Table {
        let mut out = toml::Table::new();
        for (name, value) in dependencies
            .and_then(toml::Value::as_table)
            .into_iter()
            .flatten()
        {
            if let Some(resolved) = resolved(name, value, manifest, inherited.as_ref()) {
                out.insert(name.clone(), resolved);
            }
        }
        out
    };

    let mut out = toml::Table::new();
    let mut main = resolve(table.get("dependencies"));
    // A page always has `rustx` in its vocabulary, even in an
    // application whose manifest does not say so in so many words.
    if !main.contains_key("rustx")
        && let Ok(fallback) = RUSTX.parse::<toml::Table>()
    {
        main.extend(fallback);
    }
    out.insert("dependencies".into(), toml::Value::Table(main));

    let mut targets = toml::Table::new();
    for (platform, section) in table
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
    {
        let dependencies = resolve(section.get("dependencies"));
        if !dependencies.is_empty() {
            let mut inner = toml::Table::new();
            inner.insert("dependencies".into(), toml::Value::Table(dependencies));
            targets.insert(platform.clone(), toml::Value::Table(inner));
        }
    }
    if !targets.is_empty() {
        out.insert("target".into(), toml::Value::Table(targets));
    }
    out.to_string()
}

/// The fallback `rustx`, relative to `target/rustx-editor/` of an
/// application in this repository's `apps/`.
const RUSTX: &str = "rustx = { path = \"../../../../crates/rustx\" }";

/// One dependency as the reading crate must say it, or `None` when it
/// cannot be said (inherited from a workspace that does not declare it).
fn resolved(
    name: &str,
    value: &toml::Value,
    manifest: &Path,
    inherited: Option<&(PathBuf, toml::Table)>,
) -> Option<toml::Value> {
    let Some(table) = value.as_table() else {
        // `serde = "1"`.
        return Some(value.clone());
    };
    let mut out = toml::Table::new();
    if table.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
        let (root, declared) = inherited?;
        match declared.get(name)? {
            toml::Value::String(version) => {
                out.insert("version".into(), toml::Value::String(version.clone()));
            }
            toml::Value::Table(base) => {
                out.extend(base.clone());
                absolute(&mut out, root);
            }
            _ => return None,
        }
        // What the member adds: features are added to the workspace's,
        // as cargo adds them.
        for (key, value) in table {
            match key.as_str() {
                "workspace" | "optional" => {}
                "features" => {
                    let mut features = out
                        .get("features")
                        .and_then(toml::Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    features.extend(value.as_array().cloned().unwrap_or_default());
                    out.insert("features".into(), toml::Value::Array(features));
                }
                _ => {
                    out.insert(key.clone(), value.clone());
                }
            }
        }
    } else {
        out.extend(table.clone());
        out.remove("optional");
        absolute(&mut out, manifest);
    }
    Some(toml::Value::Table(out))
}

/// A dependency's `path`, made absolute from `base`.
fn absolute(dependency: &mut toml::Table, base: &Path) {
    let Some(written) = dependency.get("path").and_then(toml::Value::as_str) else {
        return;
    };
    let absolute = base.join(written);
    let absolute = std::fs::canonicalize(&absolute).unwrap_or(absolute);
    let absolute = absolute
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    dependency.insert("path".into(), toml::Value::String(absolute));
}

/// The `[workspace.dependencies]` of the workspace the application at
/// `manifest` belongs to, with the workspace's directory: the nearest
/// manifest at or above it that has a `[workspace]`.
fn workspace_dependencies(manifest: &Path) -> Option<(PathBuf, toml::Table)> {
    let mut directory = Some(manifest);
    while let Some(here) = directory {
        if let Ok(text) = std::fs::read_to_string(here.join("Cargo.toml"))
            && let Ok(table) = text.parse::<toml::Table>()
            && let Some(workspace) = table.get("workspace").and_then(toml::Value::as_table)
        {
            let declared = workspace
                .get("dependencies")
                .and_then(toml::Value::as_table)
                .cloned()
                .unwrap_or_default();
            return Some((here.to_path_buf(), declared));
        }
        directory = here.parent();
    }
    None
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

/// Copy the build's pages into the reading crate, each with the scope
/// it is compiled with, not only the ones the editor has opened: the
/// reading crate reads all of them.
///
/// A copy the editor wrote after the build's is the editor's shadow of
/// an open page, and is left alone.
fn copied(pages: &Path, editor: &Path) {
    let listed =
        std::fs::read_to_string(pages.join(rustx_compiler::build::PAGES)).unwrap_or_default();
    let _ = std::fs::write(editor.join(rustx_compiler::build::PAGES), &listed);
    let modified = |path: &Path| {
        std::fs::metadata(path)
            .and_then(|about| about.modified())
            .ok()
    };
    for (at, found) in listed.match_indices("include!(\"") {
        let rest = &listed[at + found.len()..];
        let Some(end) = rest.find("\")") else {
            continue;
        };
        let from = pages.join(&rest[..end]);
        let to = editor.join(&rest[..end]);
        if modified(&to).is_some_and(|copy| modified(&from).is_some_and(|built| copy > built)) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&from) else {
            continue;
        };
        if let Some(parent) = to.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let text = if text.ends_with(SCOPE) {
            text
        } else {
            format!("{text}{SCOPE}")
        };
        let _ = std::fs::write(&to, text);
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

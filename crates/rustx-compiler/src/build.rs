//! What a `build.rs` calls.
//!
//! One directory of `.rsx` in, one directory of `.rs` out, each with its
//! position map beside it. Nothing here knows about cargo: a build script
//! is one caller, and the command-line tool of a later plan will be
//! another.

use std::path::{Path, PathBuf};

use crate::error::CompileError;
use crate::transpile::transpile;

/// Translate every `.rsx` under `from` into a `.rs` under `to`, keeping
/// the directory structure, and write `<name>.rsx.map` beside each one.
///
/// Returns the generated files, in a stable order, so that a build script
/// can print `rerun-if-changed` for each.
pub fn compile_directory(from: &Path, to: &Path) -> Result<Vec<PathBuf>, CompileError> {
    crate::rewrite::declare_mutating(mutating_methods(from));
    let mut sources = Vec::new();
    collect(from, &mut sources)?;
    sources.sort();

    let declared = crate::rewrite::mutating_declared();
    let mut written = Vec::new();
    for source_path in sources {
        let relative = source_path
            .strip_prefix(from)
            .unwrap_or(&source_path)
            .to_path_buf();
        let target = to.join(relative).with_extension("rs");
        let source = read(&source_path)?;

        // A page whose text, compiler and declared methods are those of the
        // last build is not translated again: its `.rs` and map are still
        // what translating it would write.
        let (key_path, map_path) = (
            target.with_extension("rsx.key"),
            target.with_extension("rsx.map"),
        );
        let key = cache_key(&source, &declared);
        if key.as_ref().is_some_and(|key| {
            std::fs::read_to_string(&key_path).is_ok_and(|there| there == *key)
                && target.is_file()
                && map_path.is_file()
        }) {
            written.push(target);
            continue;
        }

        let out = transpile(&source).map_err(|error| error.in_file(&source_path))?;

        if let Some(parent) = target.parent() {
            create_dir(parent)?;
        }
        write(&target, &out.rust)?;
        write(&map_path, &out.map.to_text())?;
        match key {
            Some(key) => write(&key_path, &key)?,
            None => {
                let _ = std::fs::remove_file(&key_path);
            }
        }
        written.push(target);
    }
    Ok(written)
}

/// What a page's translation depends on, hashed: its text, the methods
/// declared mutating and the compiler's own source. `None` when that source
/// cannot be read (an installed compiler without it): every page is then
/// translated, as before the cache.
fn cache_key(source: &str, declared: &str) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let compiler = compiler_stamp()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (compiler, declared, source).hash(&mut hasher);
    Some(format!("{:016x}", hasher.finish()))
}

/// A hash of this crate's `src/`, read once a process: a compiler changed
/// in a checkout without a new version still translates every page again.
fn compiler_stamp() -> Option<u64> {
    use std::hash::{Hash, Hasher};
    static STAMP: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *STAMP.get_or_init(|| {
        let mut files = Vec::new();
        collect_with(
            Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
            "rs",
            &mut files,
        )
        .ok()?;
        files.sort();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        env!("CARGO_PKG_VERSION").hash(&mut hasher);
        for file in &files {
            std::fs::read(file).ok()?.hash(&mut hasher);
        }
        (!files.is_empty()).then(|| hasher.finish())
    })
}

/// The names of the methods in the application's own source that take `&mut self` and are not
/// also written with `&self`: the `.rs` of its `src/` and the `.rsx` of its pages.
///
/// A page value that is a struct is called through its cell when one of these is called on it
/// (see `rewrite::declare_mutating`). A name written both ways is left out, because then the
/// text cannot say which one a call is.
pub fn mutating_methods(pages: &Path) -> Vec<String> {
    fn walk(directory: &Path, text: &mut String) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, text);
            } else if path.extension().is_some_and(|e| e == "rs" || e == "rsx")
                && let Ok(body) = std::fs::read_to_string(&path)
            {
                text.push_str(&body);
                text.push('\n');
            }
        }
    }
    let mut text = String::new();
    walk(pages, &mut text);
    if let Some(root) = pages.parent() {
        walk(&root.join("src"), &mut text);
    }
    // The pages may have been copied somewhere before they were compiled (`rustx-tree-…`): the
    // crate being built is then the one cargo says, not the one beside the pages.
    if let Some(manifest) = std::env::var_os("CARGO_MANIFEST_DIR") {
        let manifest = std::path::PathBuf::from(manifest);
        if pages.parent() != Some(manifest.as_path()) {
            walk(&manifest.join("src"), &mut text);
            walk(&manifest.join("app"), &mut text);
        }
    }
    let mut mutating = std::collections::BTreeSet::new();
    // The reads of the standard collections count as written with
    // `&self` too: a page reads `map.get(&k)` on a `HashMap` far more
    // often than it calls its own `Cache::get(&mut self)`, and the text
    // cannot tell the two apart. Taking `get` as a write made every
    // `HashMap::get` during a render a write during the render (mnemo).
    // A call to the application's own `get(&mut self)` on a page value is
    // then refused by rustc (E0596) rather than silently mistaken.
    let mut shared: std::collections::BTreeSet<String> =
        STANDARD_READS.iter().map(|name| name.to_string()).collect();
    for piece in text.split("fn ").skip(1) {
        let name: String = piece
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let rest = piece[name.len()..].trim_start();
        let rest = rest.strip_prefix('<').map_or(rest, |_| {
            rest.split_once('>')
                .map_or(rest, |(_, after)| after.trim_start())
        });
        if let Some(parameters) = rest.strip_prefix('(') {
            let first = parameters.trim_start();
            if first.starts_with("&mut self") {
                mutating.insert(name);
            } else if first.starts_with("&self")
                || first.starts_with("self")
                || first.starts_with("mut self")
            {
                shared.insert(name);
            }
        }
    }
    mutating.difference(&shared).cloned().collect()
}

/// Methods the standard library's collections and strings define with
/// `&self`: never taken as a write by their name alone.
const STANDARD_READS: &[&str] = &[
    "get",
    "get_key_value",
    "contains",
    "contains_key",
    "len",
    "is_empty",
    "iter",
    "keys",
    "values",
    "first",
    "last",
    "find",
    "position",
    "starts_with",
    "ends_with",
    "as_str",
    "as_slice",
    "to_vec",
    "to_string",
    "to_owned",
    "clone",
];

/// The same, plus the route table — for an application whose screens
/// are its files.
///
/// Routing is asked for rather than assumed: under `compile_directory` a
/// `page.rsx` is just a file, and an application that mounts its
/// components by hand (the counter, the monitor) keeps doing so. Under
/// this one, every `page.rsx` is a screen and must declare `fn Page`,
/// which is what makes a missing declaration a sentence instead of a
/// screen that never appears.
///
/// The table is written beside the pages it names, so its `include!`
/// paths are the paths they were written as, and an application
/// includes one file rather than one per screen.
pub fn compile_app(from: &Path, to: &Path) -> Result<Vec<PathBuf>, CompileError> {
    let mut written = compile_directory(from, to)?;

    let table = to.join(PAGES);
    write(&table, &crate::routes::table_for(from)?)?;
    written.push(table);

    Ok(written)
}

/// The name of the one file an application includes.
///
/// One name whatever is in it: an application writes `#[rustx::main]`
/// and the attribute includes this, so the two halves agree without the
/// developer ever being told the name.
pub const PAGES: &str = "pages.rs";

/// Every page under `from`, compiled and gathered into `pages.rs` with
/// no route table — for an application that mounts its components by
/// hand.
///
/// The pages are included flat rather than wrapped in modules of their
/// own: what such an application declares in a page it calls from its
/// own code, and a module would hide it.
pub fn compile_pages(from: &Path, to: &Path) -> Result<Vec<PathBuf>, CompileError> {
    let written = compile_directory(from, to)?;

    let mut text =
        String::from("// Generated by rustx from the pages in `app/`. Nobody edits this file.\n\n");
    for page in &written {
        if page.extension().is_some_and(|extension| extension == "rs") {
            let relative = page.strip_prefix(to).unwrap_or(page);
            text.push_str(&format!(
                "include!(\"{}\");\n",
                relative.to_string_lossy().replace('\\', "/")
            ));
        }
    }

    let gathered = to.join(PAGES);
    write(&gathered, &text)?;

    let mut written = written;
    written.push(gathered);
    Ok(written)
}

fn collect(directory: &Path, into: &mut Vec<PathBuf>) -> Result<(), CompileError> {
    collect_with(directory, "rsx", into)
}

fn collect_with(
    directory: &Path,
    wanted: &str,
    into: &mut Vec<PathBuf>,
) -> Result<(), CompileError> {
    let entries = std::fs::read_dir(directory).map_err(|error| io(directory, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io(directory, error))?;
        let path = entry.path();
        if path.is_dir() {
            collect_with(&path, wanted, into)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == wanted)
        {
            into.push(path);
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, CompileError> {
    let bytes = std::fs::read(path).map_err(|error| io(path, error))?;
    String::from_utf8(bytes).map_err(|error| {
        // Where the first byte that is not UTF-8 is, and what usually put it
        // there: an editor or a shell that saved the file in the system's
        // code page (Windows PowerShell 5.1's `Set-Content`, for one).
        let bytes = error.as_bytes();
        let at = error.utf8_error().valid_up_to();
        let before = &bytes[..at];
        let line = before.iter().filter(|&&byte| byte == b'\n').count() + 1;
        let column = String::from_utf8_lossy(
            &before[before
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |n| n + 1)..],
        )
        .chars()
        .count()
            + 1;
        CompileError {
            offset: at,
            file: path.to_path_buf(),
            line,
            column,
            message: format!(
                "byte 0x{:02X} is not UTF-8: this file was saved in another encoding \
                 (Windows-1252, say). Save it as UTF-8.",
                bytes[at]
            ),
        }
    })
}

fn write(path: &Path, contents: &str) -> Result<(), CompileError> {
    if !changed(path, contents.as_bytes()) {
        return Ok(());
    }
    std::fs::write(path, contents).map_err(|error| io(path, error))
}

/// Whether writing these bytes there would change anything.
///
/// The one question that stands between `rustx dev` and a project it
/// rebuilds for ever. `#[rustx::main]` `include!`s what this crate
/// writes, so cargo records those files as sources of the crate; a file
/// rewritten with the same bytes still gets a new modification date,
/// and cargo then finds the binary older than its sources and rebuilds.
/// That build writes them again. Nothing in the project changed, and
/// the loop never stops.
///
/// A file that cannot be read is a file to write: a missing one, and one
/// whose bytes we are not allowed to see.
pub fn changed(path: &Path, contents: &[u8]) -> bool {
    match std::fs::read(path) {
        Ok(there) => there != contents,
        Err(_) => true,
    }
}

/// Copy `from` over `to`, unless the two already hold the same bytes.
///
/// `std::fs::copy` always writes, and the file it writes is watched —
/// by cargo, when the attribute includes it, and by `rustx dev`, which
/// looks at what the project's files say.
pub fn copy_if_changed(from: &Path, to: &Path) -> std::io::Result<()> {
    let bytes = std::fs::read(from)?;
    if !changed(to, &bytes) {
        return Ok(());
    }
    std::fs::write(to, bytes)
}

fn create_dir(path: &Path) -> Result<(), CompileError> {
    std::fs::create_dir_all(path).map_err(|error| io(path, error))
}

fn io(path: &Path, error: std::io::Error) -> CompileError {
    CompileError {
        offset: 0,
        file: path.to_path_buf(),
        line: 1,
        column: 1,
        message: error.to_string(),
    }
}

/// Where the pages of the application at `manifest` are generated.
///
/// Under the application's own `target/`: outside the source tree, as
/// §7.3 asks, inside the project, which is what `rust-analyzer` needs.
/// Pages were generated in the system's temporary directory before, and
/// everything built — but an editor got nothing from them: a file
/// outside the workspace belongs to no crate, so every hover on a page
/// came back empty. `target/` is also the one directory every Rust
/// project already ignores, and two checkouts of the same project have
/// two of them, so nothing collides.
///
/// It lives here rather than in the attribute macro because three things
/// need the same answer — the macro that includes the file, the tool
/// that writes it, and the language server that hands it to
/// `rust-analyzer` — and a drift between them is a server talking about
/// a file nobody compiles.
pub fn generated_directory(manifest: &Path) -> PathBuf {
    manifest.join("target").join("rustx-pages")
}

/// The modules the application declares beside its entry point.
///
/// Read from `src/main.rs` (or `src/lib.rs`), because an attribute macro
/// is given the function it is written on and not the file around it,
/// and `Span::source_file` is not stable. A `mod` is declared on a line
/// of its own in every Rust file anyone writes, which is what makes
/// reading it this way honest rather than clever.
pub fn modules_of(manifest: &Path) -> Vec<String> {
    modules_with_cfg_of(manifest)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// The same, each with the `#[cfg(…)]` lines written just above its
/// `mod`: a module compiled only with a feature is opened only with it,
/// or a build without the feature fails on a `use` of a module that is
/// not there.
/// The `pub fn` names that two or more of these modules export, with the
/// modules that export each.
///
/// The pages open every module by glob, and two globs that bring one name
/// make it ambiguous wherever a page writes it, even as a fresh binding:
/// `let clock = …` failed with `E0659` when two modules had a `fn clock`.
/// Only the top level of `src/<module>.rs` or `src/<module>/mod.rs` is read.
pub fn functions_in_several(manifest: &Path, modules: &[String]) -> Vec<(String, Vec<String>)> {
    in_several(manifest, modules, &["fn"])
}

/// The public type names (`struct`, `enum`, `union`, `trait`, `type`) that
/// two or more of these modules export, with the modules that export each.
/// The pages' globs make such a name ambiguous (`E0659`) where a page writes
/// it; rustc then names the two globs but not `#[rustx::main]`, which wrote them.
pub fn types_in_several(manifest: &Path, modules: &[String]) -> Vec<(String, Vec<String>)> {
    in_several(
        manifest,
        modules,
        &["struct", "enum", "union", "trait", "type"],
    )
}

fn in_several(manifest: &Path, modules: &[String], kinds: &[&str]) -> Vec<(String, Vec<String>)> {
    let mut seen: Vec<(String, Vec<String>)> = Vec::new();
    for module in modules {
        for name in items_in(&module_source(manifest, module), true, kinds) {
            match seen.iter_mut().find(|(already, _)| *already == name) {
                Some((_, by)) if !by.contains(module) => by.push(module.clone()),
                Some(_) => {}
                None => seen.push((name, vec![module.clone()])),
            }
        }
    }
    seen.retain(|(_, by)| by.len() > 1);
    seen
}

/// The `fn` names of `src/main.rs` (or `src/lib.rs`) that an opened module
/// also exports. The pages open the crate root by glob as well, so such a
/// name is ambiguous (`E0659`); an explicit `use` of the root's own wins.
pub fn root_functions_also_in_modules(manifest: &Path, modules: &[String]) -> Vec<String> {
    let root = std::fs::read_to_string(manifest.join("src/main.rs"))
        .or_else(|_| std::fs::read_to_string(manifest.join("src/lib.rs")))
        .unwrap_or_default();
    let exported: Vec<String> = modules
        .iter()
        .flat_map(|module| items_in(&module_source(manifest, module), true, &["fn"]))
        .collect();
    let mut found: Vec<String> = items_in(&root, false, &["fn"])
        .into_iter()
        .filter(|name| name != "main" && exported.contains(name))
        .collect();
    found.dedup();
    found
}

fn module_source(manifest: &Path, module: &str) -> String {
    std::fs::read_to_string(manifest.join("src").join(format!("{module}.rs")))
        .or_else(|_| std::fs::read_to_string(manifest.join("src").join(module).join("mod.rs")))
        .unwrap_or_default()
}

/// The top-level names of a file's items of these kinds (`fn`, `struct`…),
/// only the `pub` ones when asked.
fn items_in(source: &str, public_only: bool, kinds: &[&str]) -> Vec<String> {
    use proc_macro2::{Delimiter, TokenTree};
    let Ok(tokens) = source.parse::<proc_macro2::TokenStream>() else {
        return Vec::new();
    };
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let mut names = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let TokenTree::Ident(word) = token else {
            continue;
        };
        if !kinds.iter().any(|kind| word == kind) {
            continue;
        }
        // `pub fn`, `pub(crate) fn`, `pub async fn`, `pub const unsafe fn`…
        let public = tokens[..at]
            .iter()
            .rev()
            .find(|before| match before {
                TokenTree::Ident(word) => {
                    !["async", "const", "unsafe", "extern"].contains(&word.to_string().as_str())
                }
                TokenTree::Literal(_) => false,
                TokenTree::Group(group) => group.delimiter() != Delimiter::Parenthesis,
                TokenTree::Punct(_) => true,
            })
            .is_some_and(|before| matches!(before, TokenTree::Ident(word) if word == "pub"));
        let Some(TokenTree::Ident(name)) = tokens.get(at + 1) else {
            continue;
        };
        if public || !public_only {
            names.push(name.to_string());
        }
    }
    names
}

pub fn modules_with_cfg_of(manifest: &Path) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    for entry in ["src/main.rs", "src/lib.rs"] {
        let Ok(source) = std::fs::read_to_string(manifest.join(entry)) else {
            continue;
        };
        let mut cfgs: Vec<String> = Vec::new();
        for line in source.lines() {
            let line = line.trim();
            if line.starts_with("//") {
                continue;
            }
            if line.starts_with("#[cfg") && line.ends_with(']') {
                cfgs.push(line.to_string());
                continue;
            }
            let pending = std::mem::take(&mut cfgs);
            let declaration = line
                .strip_prefix("pub(crate) ")
                .or_else(|| line.strip_prefix("pub "))
                .unwrap_or(line);
            let Some(rest) = declaration.strip_prefix("mod ") else {
                continue;
            };
            let Some(name) = rest.strip_suffix(';') else {
                continue;
            };
            let name = name.trim();
            if name
                .chars()
                .all(|letter| letter.is_alphanumeric() || letter == '_')
                && !name.is_empty()
                && !found.iter().any(|(already, _)| already == name)
            {
                found.push((name.to_string(), pending));
            }
        }
    }
    found
}

#[cfg(test)]
mod several {
    #[test]
    fn a_public_function_in_two_modules_is_found_and_a_private_one_is_not() {
        let app = std::env::temp_dir().join(format!("rustx-several-{}", std::process::id()));
        std::fs::create_dir_all(app.join("src/ui")).expect("a directory");
        std::fs::write(
            app.join("src/sim.rs"),
            "pub struct Tick; fn tick() {}\npub async fn clock() {}\npub fn only_here() {}",
        )
        .expect("a module");
        std::fs::write(
            app.join("src/ui/mod.rs"),
            "pub(crate) const fn clock() {}\nfn tick() {}\nmod inner { pub fn only_here() {} }",
        )
        .expect("a module");
        let found = super::functions_in_several(&app, &["sim".into(), "ui".into()]);
        assert_eq!(
            found,
            vec![(
                "clock".to_string(),
                vec!["sim".to_string(), "ui".to_string()]
            )]
        );
        // B-073: a `fn` of `main.rs`, public or not, named like a module's.
        std::fs::write(
            app.join("src/main.rs"),
            "mod sim;\nfn only_here() {}\nfn tick() {}\nfn main() {}",
        )
        .expect("a root");
        let root = super::root_functions_also_in_modules(&app, &["sim".into(), "ui".into()]);
        assert_eq!(root, vec!["only_here".to_string()]);
        let _ = std::fs::remove_dir_all(&app);
    }

    #[test]
    fn a_public_type_in_two_modules_is_found() {
        let app = std::env::temp_dir().join(format!("rustx-several-types-{}", std::process::id()));
        std::fs::create_dir_all(app.join("src")).expect("a directory");
        std::fs::write(
            app.join("src/a.rs"),
            "pub struct Mask;\npub enum Kind {}\nstruct Hidden;\npub fn Mask2() {}",
        )
        .expect("a module");
        std::fs::write(
            app.join("src/b.rs"),
            "pub(crate) type Mask = u8;\npub struct Hidden;\nimpl X { pub type Kind = u8; }",
        )
        .expect("a module");
        let found = super::types_in_several(&app, &["a".into(), "b".into()]);
        assert_eq!(
            found,
            vec![("Mask".to_string(), vec!["a".to_string(), "b".to_string()])]
        );
        let _ = std::fs::remove_dir_all(&app);
    }
}

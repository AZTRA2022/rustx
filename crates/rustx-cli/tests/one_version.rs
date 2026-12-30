//! One version of rustx, written in one place.
//!
//! The truth is `version` in `[workspace.package]` of the root Cargo.toml.
//! Every place that names "the current rustx" either reads it (the crates,
//! `rustx new`, the site) or is a copy, and every copy is checked here. A
//! copy that drifted is how the site came to say 0.5.3 of a workspace at
//! 0.6.1, and `rustx new` to write `0.6`. `scripts/set-version.sh X.Y.Z`
//! rewrites the copies; this test says which one it missed.
//!
//! What is not checked, on purpose: history (CHANGELOG.md's older sections,
//! the "To 0.6.0" sections of upgrading.mdx), the version of an example
//! application (`my-app` 0.1.0), and third-party dependencies.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The lines of one `[section]` of a TOML file, header excluded.
fn section<'a>(toml: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("[{name}]");
    toml.lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .collect()
}

/// The value of `key = "…"` in `line`, if it has one.
fn quoted<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let at = line.find(&format!("{key} = \""))? + key.len() + 4;
    line[at..].split('"').next()
}

fn truth() -> String {
    let manifest = read("Cargo.toml");
    section(&manifest, "workspace.package")
        .into_iter()
        .find_map(|line| {
            line.starts_with("version")
                .then(|| quoted(line, "version"))
                .flatten()
        })
        .expect("version in [workspace.package]")
        .to_string()
}

fn files_under(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files_under(&path, extension, out);
        } else if path.extension().is_some_and(|e| e == extension) {
            out.push(path);
        }
    }
}

/// Every `0.x.y`-shaped literal in `text`.
fn version_literals(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let starts = bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric());
        if starts {
            let end = text[i..]
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .map_or(text.len(), |n| i + n);
            let candidate = text[i..end].trim_end_matches('.');
            if candidate.split('.').count() == 3 && candidate.split('.').all(|p| !p.is_empty()) {
                found.push(candidate.to_string());
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    found
}

#[test]
fn the_command_line_is_the_version_of_the_workspace() {
    assert_eq!(env!("CARGO_PKG_VERSION"), truth());
}

#[test]
fn every_framework_crate_reads_the_workspace_version() {
    let mut manifests = Vec::new();
    for entry in fs::read_dir(root().join("crates")).expect("crates/") {
        let manifest = entry.expect("an entry").path().join("Cargo.toml");
        if manifest.exists() {
            manifests.push(manifest);
        }
    }
    assert!(manifests.len() >= 9, "the framework crates: {manifests:?}");
    for manifest in manifests {
        let text = fs::read_to_string(&manifest).expect("a manifest");
        assert!(
            section(&text, "package")
                .iter()
                .any(|l| l.trim() == "version.workspace = true"),
            "{} writes its own version instead of `version.workspace = true`",
            manifest.display()
        );
        for line in text.lines() {
            let internal = line.starts_with("rustx-") && line.contains("path = \"../rustx");
            assert!(
                !internal,
                "{}: a sibling named by path and version instead of `.workspace = true` \
                 ([workspace.dependencies] of the root Cargo.toml):\n{line}",
                manifest.display()
            );
        }
    }
}

#[test]
fn the_internal_dependencies_ask_for_the_workspace_version() {
    let version = truth();
    let manifest = read("Cargo.toml");
    let internal: Vec<&str> = section(&manifest, "workspace.dependencies")
        .into_iter()
        .filter(|line| line.starts_with("rustx-"))
        .collect();
    assert!(
        internal.len() >= 7,
        "rustx-* in [workspace.dependencies]: {internal:?}"
    );
    for line in internal {
        assert_eq!(quoted(line, "version"), Some(version.as_str()), "{line}");
    }
}

#[test]
fn the_editor_extension_has_the_workspace_version() {
    let version = truth();
    for file in [
        "editors/vscode/package.json",
        "editors/vscode/package-lock.json",
    ] {
        let text = read(file);
        let first = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("\"version\": \""))
            .and_then(|rest| rest.split('"').next());
        assert_eq!(first, Some(version.as_str()), "{file}");
    }
}

#[test]
fn the_readmes_name_the_workspace_version() {
    let version = truth();
    let readme = read("README.md");
    for wanted in [
        format!("The workspace is `{version}`"),
        format!("all published at `{version}`"),
        format!("rustx-framework-extension-{version}.vsix"),
    ] {
        assert!(
            readme.contains(&wanted),
            "README.md does not say {wanted:?}"
        );
    }
    let mut readmes = Vec::new();
    files_under(&root().join("crates"), "md", &mut readmes);
    for path in readmes {
        let text = fs::read_to_string(&path).expect("a readme");
        for line in text
            .lines()
            .filter(|l| l.contains("package = \"rustx-app\""))
        {
            assert_eq!(
                quoted(line, "version"),
                Some(version.as_str()),
                "{}: {line}",
                path.display()
            );
        }
        // `rustx-os = "0.9"`: a crate asked for by major and minor.
        let minor = version.rsplit_once('.').expect("x.y.z").0;
        for line in text
            .lines()
            .filter(|l| l.starts_with("rustx-") && l.contains(" = \""))
        {
            assert_eq!(
                line.split('"').nth(1),
                Some(minor),
                "{}: {line}",
                path.display()
            );
        }
    }
}

#[test]
fn the_changelog_ends_with_the_workspace_version() {
    let changelog = read("CHANGELOG.md");
    let newest = changelog
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .find_map(|rest| {
            let word = rest.split_whitespace().next()?;
            word.starts_with(|c: char| c.is_ascii_digit())
                .then_some(word)
        });
    assert_eq!(
        newest,
        Some(truth().as_str()),
        "the newest `## x.y.z` of CHANGELOG.md"
    );
}

/// The site reads the version at build time (site/lib/rustx-version.ts),
/// and the docs write `{{rustx_version}}` where it goes.
#[test]
fn the_site_writes_no_version_of_its_own() {
    for page in ["site/app/page.tsx", "site/app/faq/page.tsx"] {
        let text = read(page);
        assert!(
            text.contains("RUSTX_VERSION"),
            "{page} does not read RUSTX_VERSION"
        );
        let literals = version_literals(&text);
        assert!(
            literals.is_empty(),
            "{page} writes a version out: {literals:?}"
        );
    }
    // The version is compiled into every docs page, so the bundler must
    // compile them again when it changes: with no dependency on Cargo.toml,
    // its cache kept serving pages that said 0.7.1 under 0.9.0.
    let config = read("site/source.config.ts");
    assert!(
        config.contains("addDependency(RUSTX_MANIFEST)"),
        "site/source.config.ts makes the root Cargo.toml a dependency of the pages"
    );
    let changelog = read("site/app/changelog/page.tsx");
    assert!(
        changelog.contains("readChangelog()"),
        "the changelog page reads CHANGELOG.md"
    );

    let mut pages = Vec::new();
    files_under(&root().join("site/content/docs"), "mdx", &mut pages);
    assert!(!pages.is_empty());
    for path in pages {
        let text = fs::read_to_string(&path).expect("a page");
        let upgrading = path.ends_with("tooling/upgrading.mdx");
        let mut history = false;
        for line in text.lines() {
            // The "To X.Y.Z" sections of upgrading.mdx are the history.
            if line.starts_with("## ") {
                history = upgrading && line.starts_with("## To ");
            }
            if history {
                continue;
            }
            let current = ((line.contains("package = \"rustx-app\"")
                || line.contains("rustx-native = {"))
                && line.contains("version = \""))
                || line.contains("The workspace is at")
                || line.contains("rustx-framework-extension-");
            if current {
                assert!(
                    line.contains("{{rustx_version}}"),
                    "{}: write `{{{{rustx_version}}}}`, not a version:\n{line}",
                    path.display()
                );
            }
        }
    }
}

//! `rustx package`: the folder that ships, and the archive of it.
//!
//! What this answers, said plainly, because the documentation used to
//! say "not written" for all of it: a rustx application is not one
//! file in spirit, but it carries no engine beside it: rustx's native
//! engine is linked into the `.exe`, which draws its own window, so the
//! folder holds the binary and the application's own
//! `assets/`, which the runtime looks for beside the executable before
//! it looks anywhere else.
//!
//! This command builds, stamps, gathers what the binary needs, writes a
//! manifest of what it gathered, and optionally puts the whole thing in
//! one `.zip`.
//!
//! What it deliberately does not do is invent a format. The folder is
//! the artefact; the archive is the same folder, zipped, because that
//! is what a release page holds and what the updater in `rustx-os`
//! knows how to read.

use std::path::{Path, PathBuf};

use crate::{build, installer, zip};

/// What was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// A debug package, for somebody who wants to hand a colleague the
    /// build they are looking at. `rustx package` means `--release`,
    /// because a package is what ships.
    pub debug: bool,
    /// Where the folder goes. `dist/` beside the project by default.
    pub out: Option<PathBuf>,
    /// Also write the `.zip`.
    pub archive: bool,
    /// Then put the `.zip` and its `.sha256` on a GitHub release, with
    /// `gh`: what `Config::updates` reads.
    pub publish: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            debug: false,
            out: None,
            archive: true,
            publish: false,
        }
    }
}

/// What came out.
#[derive(Debug, Clone)]
pub struct Packaged {
    pub directory: PathBuf,
    pub archive: Option<PathBuf>,
    pub files: usize,
    pub bytes: u64,
    /// Whether `signtool` signed the binary, and what it said if it was
    /// asked to and could not.
    pub signed: Option<Result<String, String>>,
    /// The installer, or the reason there is not one.
    pub installer: installer::Made,
    /// Whether `--publish` was asked: the hint about publishing by hand is
    /// then not printed.
    pub published: bool,
}

/// The name of the manifest this writes, and the updater reads.
pub const MANIFEST: &str = "rustx-release.json";

/// Build, gather, and say what the artefact is.
pub fn run(project: &Path, options: &Options) -> Result<Packaged, String> {
    let release = !options.debug;
    let read = build::read(project)?;
    let exe = build::run(release, project)?;

    let folder = release_name(
        &slug(&read.about.name),
        &read.about.version,
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let into = options
        .out
        .clone()
        .unwrap_or_else(|| project.join("dist"))
        .join(&folder);

    // A package is a statement about a moment, so the folder is the
    // moment and not an accumulation of them: a file left over from a
    // build two versions ago, copied into a release because it happened
    // to be in the directory, is the oldest packaging bug there is.
    if into.exists() {
        std::fs::remove_dir_all(&into).map_err(|error| {
            format!(
                "{} could not be emptied ({error}). Is a window of the last package \
                 still running, or a file manager open in it?",
                into.display()
            )
        })?;
    }
    std::fs::create_dir_all(&into)
        .map_err(|error| format!("{} could not be made ({error}).", into.display()))?;

    let mut gathered: Vec<(String, PathBuf)> = Vec::new();
    gather_beside(&exe, &mut gathered)?;
    gather_assets(project, &mut gathered)?;
    if cfg!(target_os = "macos") {
        // A bundle cannot carry a stamp, so the licence travels as an asset.
        if let Some(path) = licence_path(project) {
            gathered.push(("assets/LICENSE".to_string(), path));
        }
        in_a_bundle(&mut gathered, &read.about.name, &read.binary);
    }

    let mut bytes = 0_u64;
    for (name, path) in &gathered {
        let destination = into.join(name);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{} could not be made ({error}).", parent.display()))?;
        }
        std::fs::copy(path, &destination).map_err(|error| {
            format!(
                "{} could not be copied to {} ({error}).",
                path.display(),
                destination.display()
            )
        })?;
        bytes += std::fs::metadata(&destination)
            .map(|it| it.len())
            .unwrap_or(0);
    }

    if cfg!(target_os = "macos") {
        finish_the_bundle(&into, &read)?;
    }

    // The binary may install itself: stamped before it is signed, because a
    // signature covers what is in the file. A Mac bundle says it in its
    // Info.plist instead, which the resources step wrote.
    if !cfg!(target_os = "macos") {
        rustx_os::install::write_stamp(
            &into.join(exe.file_name().unwrap_or_default()),
            &rustx_os::install::Stamp {
                name: read.about.name.clone(),
                version: read.about.version.clone(),
                publisher: read.about.publisher.clone(),
                license: licence_of(project).unwrap_or_default(),
            },
        )
        .map_err(|error| format!("the install stamp could not be written ({error})."))?;
    }
    let signed = if cfg!(target_os = "macos") {
        sign_bundle(&into)
    } else {
        sign(&into.join(exe.file_name().unwrap_or_default()))
    };

    let manifest = manifest_of(&read, &into, &gathered)?;
    std::fs::write(into.join(MANIFEST), manifest)
        .map_err(|error| format!("the release manifest could not be written ({error}).",))?;

    // Before the archive, so that whatever the installer step leaves
    // inside the folder -- on Linux, the desktop entry and the install
    // script -- is in the `.zip` a release page holds.
    let made = installer::make(&read, project, &into, &read.binary);

    let archive = if options.archive {
        let path = into.parent().unwrap_or(&into).join(format!("{folder}.zip"));
        zip::write(&into, &path)?;
        write_digest(&path)?;
        Some(path)
    } else {
        None
    };

    Ok(Packaged {
        published: options.publish,
        installer: made,
        directory: into,
        archive,
        files: gathered.len() + 1,
        bytes,
        signed,
    })
}

/// The binary: the native engine is linked into it, so nothing else of the
/// build directory travels.
fn gather_beside(exe: &Path, into: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let name = exe
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    if !exe.is_file() {
        return Err(format!(
            "{} was built and is not there, so there is nothing to package.",
            exe.display()
        ));
    }
    into.push((name, exe.to_path_buf()));
    Ok(())
}

fn walk(directory: &Path, prefix: &str, into: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if path.is_dir() {
            walk(&path, &name, into);
        } else if path.is_file() {
            into.push((name, path));
        }
    }
}

/// The application's own `assets/`, beside the binary.
///
/// They are also carried *inside* the binary by `#[rustx::main]`, and
/// the runtime prefers what is on disk beside the executable — so
/// copying them here is what lets somebody swap a logo or patch the
/// document in a shipped package without a compiler. An application
/// with no `assets/` has nothing to copy and that is not an error.
fn licence_path(project: &Path) -> Option<PathBuf> {
    ["LICENSE", "LICENSE.txt", "LICENSE.md"]
        .iter()
        .map(|name| project.join(name))
        .find(|path| path.is_file())
}

fn licence_of(project: &Path) -> Option<String> {
    std::fs::read_to_string(licence_path(project)?).ok()
}

fn gather_assets(project: &Path, into: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let root = project.join("assets");
    if !root.is_dir() {
        return Ok(());
    }
    let mut found = Vec::new();
    walk(&root, "assets", &mut found);
    // The bundle the attribute built is already in `assets/`, and the
    // document too; nothing is filtered out here, because what the
    // runtime reads beside the binary has to be the whole directory or
    // a page will name a file that is not there.
    into.extend(found);
    Ok(())
}

/// On macOS the folder is not the application: a bundle is.
///
/// A loose binary on a Mac has no name in the Dock, no icon, no
/// `Info.plist` and no way to be dragged into Applications. So the
/// gathered names are rewritten into the layout Apple documents, and
/// nothing is copied twice.
///
/// The binary stays beside its `assets/`, which is `Contents/MacOS`:
/// the runtime reads them from the executable's own directory, and
/// putting them in `Contents/Resources` where Apple would want them
/// would mean a bundle whose pages do not load.
fn in_a_bundle(gathered: &mut [(String, PathBuf)], name: &str, binary: &str) {
    let app = format!("{name}.app");
    for (held, _) in gathered.iter_mut() {
        *held = if held.as_str() == binary {
            format!("{app}/Contents/MacOS/{binary}")
        } else {
            format!("{app}/Contents/MacOS/{held}")
        };
    }
}

/// `Info.plist` for the bundle.
///
/// `"true"` and `"false"` become `<true/>` and `<false/>`: a boolean
/// written as a string is read as true whatever it says, which would
/// make `LSUIElement` impossible to turn off.
fn info_plist(pairs: &[(&str, &str)]) -> String {
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \
         \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n",
    );
    for (key, value) in pairs {
        let held = if *value == "true" || *value == "false" {
            format!("  <{value}/>\n")
        } else {
            format!("  <string>{}</string>\n", escaped_xml(value))
        };
        text.push_str(&format!("  <key>{}</key>\n{held}", escaped_xml(key)));
    }
    text.push_str("</dict>\n</plist>\n");
    text
}

fn escaped_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// What the copy loop could not copy: the property list and the icon.
fn finish_the_bundle(into: &Path, read: &build::Project) -> Result<(), String> {
    let name = &read.about.name;
    let slug = slug(name);
    let contents = into.join(format!("{name}.app")).join("Contents");
    let binary = contents.join("MacOS").join(&read.binary);
    if !binary.is_file() {
        return Err(format!(
            "{} is not there, so the bundle has no executable.",
            binary.display()
        ));
    }

    let icon = read
        .icon
        .as_deref()
        .filter(|path| path.extension().is_some_and(|kind| kind == "icns"));
    let icon_name = format!("{slug}.icns");
    // Without an `.icns`, the PNG beside the logo is put into one.
    let png = read
        .icon
        .as_deref()
        .map(|path| path.with_extension("png"))
        .filter(|path| path.is_file());
    if icon.is_some() || png.is_some() {
        let resources = contents.join("Resources");
        std::fs::create_dir_all(&resources)
            .map_err(|error| format!("{} could not be made ({error}).", resources.display()))?;
        if let Some(icon) = icon {
            std::fs::copy(icon, resources.join(&icon_name))
                .map_err(|error| format!("{} could not be copied ({error}).", icon.display()))?;
        } else if let Some(png) = &png {
            let bytes = std::fs::read(png)
                .map_err(|error| format!("{} could not be read ({error}).", png.display()))?;
            let icns = crate::icon::icns_from_png(&bytes)
                .map_err(|why| format!("{}: {why}", png.display()))?;
            std::fs::write(resources.join(&icon_name), icns)
                .map_err(|error| format!("the .icns could not be written ({error})."))?;
        }
    }

    let version = read.about.version.clone();
    let publisher = read.about.publisher.clone();
    let identifier = format!("dev.rustx.{slug}");
    let mut keys: Vec<(&str, &str)> = vec![
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleDisplayName", name),
        ("CFBundleExecutable", &read.binary),
        ("CFBundleIdentifier", &identifier),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", name),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", &version),
        ("CFBundleVersion", &version),
        ("LSMinimumSystemVersion", "11.0"),
        ("NSHighResolutionCapable", "true"),
        ("NSSupportsAutomaticGraphicsSwitching", "true"),
        // The binary may install itself: see `rustx_os::install::read_stamp`.
        ("RustxInstallable", "true"),
        ("RustxPublisher", &publisher),
    ];
    if icon.is_some() || png.is_some() {
        keys.push(("CFBundleIconFile", &icon_name));
    }
    // macOS ends an app that touches the camera or microphone without saying why.
    let reasons: Vec<(&str, String)> = read
        .permissions
        .iter()
        .filter_map(|permission| usage_key(permission))
        .map(|key| (key, format!("{name} uses this to do what you asked of it.")))
        .collect();
    for (key, why) in &reasons {
        keys.push((key, why));
    }
    write_text(&contents.join("Info.plist"), &info_plist(&keys))?;

    Ok(())
}

/// The Info.plist key macOS wants for a permission an application names.
fn usage_key(permission: &str) -> Option<&'static str> {
    match permission {
        "camera" => Some("NSCameraUsageDescription"),
        "microphone" => Some("NSMicrophoneUsageDescription"),
        "location" => Some("NSLocationUsageDescription"),
        _ => None,
    }
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{} could not be made ({error}).", parent.display()))?;
    }
    std::fs::write(path, text)
        .map_err(|error| format!("{} could not be written ({error}).", path.display()))
}

/// `signtool`, if the machine has one and the project asked for it.
///
/// Three environment variables and no configuration file, because
/// signing credentials are not something to write into a repository:
///
/// - `RUSTX_SIGN_PFX` and `RUSTX_SIGN_PASSWORD`: a certificate file.
/// - `RUSTX_SIGN_SUBJECT`: a certificate already in the machine's
///   store, by its subject name.
///
/// With none of them set, nothing is signed and nothing is said: an
/// unsigned build is the normal case for anybody who has not bought a
/// certificate. With one of them set and no `signtool` on the PATH, it
/// is an error with the reason, because a developer who asked for a
/// signature and got silence would ship unsigned without knowing.
pub fn sign(exe: &Path) -> Option<Result<String, String>> {
    let pfx = std::env::var("RUSTX_SIGN_PFX").ok();
    let subject = std::env::var("RUSTX_SIGN_SUBJECT").ok();
    if pfx.is_none() && subject.is_none() {
        return None;
    }

    let mut command = std::process::Command::new("signtool");
    command.arg("sign").arg("/fd").arg("SHA256").arg("/tr");
    command
        .arg("http://timestamp.digicert.com")
        .arg("/td")
        .arg("SHA256");
    if let Some(pfx) = &pfx {
        command.arg("/f").arg(pfx);
        if let Ok(password) = std::env::var("RUSTX_SIGN_PASSWORD") {
            command.arg("/p").arg(password);
        }
    } else if let Some(subject) = &subject {
        command.arg("/n").arg(subject);
    }
    command.arg(exe);

    match command.output() {
        Ok(output) if output.status.success() => Some(Ok(format!(
            "signed with {}",
            pfx.or(subject).unwrap_or_default()
        ))),
        Ok(output) => Some(Err(format!(
            "signtool refused: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))),
        Err(error) => Some(Err(format!(
            "signing was asked for and `signtool` could not be run ({error}). It comes \
             with the Windows SDK; the Developer Command Prompt has it on the PATH."
        ))),
    }
}

/// Sign the `.app` with `RUSTX_MAC_IDENTITY` (`-` signs ad hoc, which needs no
/// certificate), and notarise it when `RUSTX_NOTARY_PROFILE` names a
/// `notarytool` keychain profile.
fn sign_bundle(into: &Path) -> Option<Result<String, String>> {
    let identity = std::env::var("RUSTX_MAC_IDENTITY").ok()?;
    let bundle = std::fs::read_dir(into)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|e| e == "app"))?;
    let run = |program: &str, args: &[&std::ffi::OsStr]| -> Result<(), String> {
        let out = std::process::Command::new(program)
            .args(args)
            .output()
            .map_err(|e| format!("`{program}` could not be run ({e})"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "`{program}` refused: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    };
    let os = |text: &'static str| std::ffi::OsStr::new(text);
    let mut said = format!("signed with {identity}");
    let outcome = (|| {
        run(
            "codesign",
            &[
                os("--force"),
                os("--deep"),
                os("--options"),
                os("runtime"),
                os("--sign"),
                std::ffi::OsStr::new(&identity),
                bundle.as_os_str(),
            ],
        )?;
        if let Ok(profile) = std::env::var("RUSTX_NOTARY_PROFILE") {
            let zip = bundle.with_extension("notarize.zip");
            run(
                "ditto",
                &[
                    os("-c"),
                    os("-k"),
                    os("--keepParent"),
                    bundle.as_os_str(),
                    zip.as_os_str(),
                ],
            )?;
            let sent = run(
                "xcrun",
                &[
                    os("notarytool"),
                    os("submit"),
                    zip.as_os_str(),
                    os("--keychain-profile"),
                    std::ffi::OsStr::new(&profile),
                    os("--wait"),
                ],
            );
            let _ = std::fs::remove_file(&zip);
            sent?;
            run("xcrun", &[os("stapler"), os("staple"), bundle.as_os_str()])?;
            said.push_str(" and notarised");
        }
        Ok(())
    })();
    Some(outcome.map(|()| said))
}

/// The manifest an updater reads: what this release is, and the digest
/// of every file in it.
///
/// JSON by hand, for the reason the rest of this crate gives: a command
/// line is not where this project starts taking dependencies, and the
/// shape written here is four keys and a list.
fn manifest_of(
    read: &build::Project,
    into: &Path,
    gathered: &[(String, PathBuf)],
) -> Result<String, String> {
    let mut files: Vec<String> = Vec::new();
    for (name, _) in gathered {
        let path = into.join(name);
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("{} could not be read back ({error}).", path.display()))?;
        files.push(format!(
            "    {{ \"name\": {}, \"size\": {}, \"sha256\": \"{}\" }}",
            quoted(name),
            bytes.len(),
            rustx_os::digest::sha256_hex(&bytes)
        ));
    }
    files.sort();
    Ok(format!(
        "{{\n  \"name\": {},\n  \"version\": {},\n  \"binary\": {},\n  \"os\": {},\n  \
         \"arch\": {},\n  \"files\": [\n{}\n  ]\n}}\n",
        quoted(&read.about.name),
        quoted(&read.about.version),
        quoted(&format!("{}{}", read.binary, std::env::consts::EXE_SUFFIX)),
        quoted(std::env::consts::OS),
        quoted(std::env::consts::ARCH),
        files.join(",\n")
    ))
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if (other as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", other as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// A name as a folder name: lowercase, one dash where anything that is
/// not a letter or a digit was.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "app".to_string()
    } else {
        trimmed
    }
}

/// `<slug>-<version>-<os>-<arch>`: the folder, and the archive's name.
/// The processor is in it because the updater picks the archive by name,
/// and an arm64 machine handed the x86_64 one is handed a program that
/// does not start.
pub fn release_name(slug: &str, version: &str, os: &str, arch: &str) -> String {
    format!("{slug}-{version}-{os}-{arch}")
}

/// The tag a release of `version` is published under.
pub fn tag_of(version: &str) -> String {
    format!("v{}", version.trim_start_matches(['v', 'V']))
}

/// The `gh` command that publishes an archive and its digest: `gh release
/// create` for a tag that has no release yet, `gh release upload
/// --clobber` to add this system's archive to one that exists (the
/// archive of another system, published from another machine). The
/// repository is `gh`'s own choice: `GH_REPO`, else the git remote of the
/// directory it is run in.
pub fn publish_arguments(version: &str, files: &[PathBuf], exists: bool) -> Vec<String> {
    let tag = tag_of(version);
    let mut arguments: Vec<String> = vec!["release".into()];
    if exists {
        arguments.extend(["upload".into(), tag]);
        arguments.extend(files.iter().map(|file| file.display().to_string()));
        arguments.push("--clobber".into());
    } else {
        arguments.extend(["create".into(), tag.clone()]);
        arguments.extend(files.iter().map(|file| file.display().to_string()));
        arguments.extend([
            "--title".into(),
            tag,
            "--notes".into(),
            format!("Version {}.", version.trim_start_matches(['v', 'V'])),
        ]);
    }
    arguments
}

/// Publish the archive and its `.sha256` on the release of `version`, with
/// `gh` (logged in with `gh auth login`). Says what it did, or what to type
/// by hand when it could not.
pub fn publish(version: &str, archive: &Path) -> Result<String, String> {
    let mut digest = archive.as_os_str().to_os_string();
    digest.push(".sha256");
    let files = vec![archive.to_path_buf(), PathBuf::from(digest)];
    let by_hand = format!(
        "gh {}",
        publish_arguments(version, &files, false)
            .iter()
            .map(|word| if word.contains(' ') {
                format!("'{word}'")
            } else {
                word.clone()
            })
            .collect::<Vec<_>>()
            .join(" ")
    );
    let tag = tag_of(version);
    let exists = match std::process::Command::new("gh")
        .args(["release", "view", &tag])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        Ok(status) => status.success(),
        Err(error) => {
            return Err(format!(
                "`gh` could not be started ({error}): install the GitHub command line \
                 (https://cli.github.com), `gh auth login`, then run again, or publish \
                 by hand:\n  {by_hand}"
            ));
        }
    };
    let status = std::process::Command::new("gh")
        .args(publish_arguments(version, &files, exists))
        .status()
        .map_err(|error| format!("`gh` could not be started ({error})"))?;
    if !status.success() {
        return Err(format!(
            "`gh` did not publish the release ({status}). By hand:\n  {by_hand}"
        ));
    }
    Ok(format!(
        "{} {tag}: {} and its .sha256",
        if exists {
            "added to the release"
        } else {
            "published the release"
        },
        archive.file_name().unwrap_or_default().to_string_lossy()
    ))
}

/// `<archive>.sha256`, in `sha256sum`'s format: the file the updater looks
/// for beside the archive on a release page. Without it the download is
/// checked against nothing but its size.
fn write_digest(archive: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(archive)
        .map_err(|error| format!("{} could not be read ({error}).", archive.display()))?;
    let name = archive
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let mut path = archive.as_os_str().to_os_string();
    path.push(".sha256");
    let path = PathBuf::from(path);
    std::fs::write(
        &path,
        format!("{}  {name}\n", rustx_os::digest::sha256_hex(&bytes)),
    )
    .map_err(|error| format!("{} could not be written ({error}).", path.display()))?;
    Ok(path)
}

/// What to print about a package, for a person rather than a script.
pub fn says_what_it_made(packaged: &Packaged) -> String {
    let mut said = format!(
        "rustx: {} files, {:.1} MB, in {}\n",
        packaged.files,
        packaged.bytes as f64 / 1_048_576.0,
        packaged.directory.display()
    );
    if let Some(archive) = &packaged.archive {
        let size = std::fs::metadata(archive).map(|it| it.len()).unwrap_or(0);
        said.push_str(&format!(
            "rustx: {} ({:.1} MB)\n",
            archive.display(),
            size as f64 / 1_048_576.0
        ));
        said.push_str(&format!(
            "rustx: {}.sha256 (publish it beside the .zip: the updater checks the download against it)\n",
            archive.display()
        ));
        if !packaged.published {
            said.push_str(
                "rustx: to publish both: `rustx package --publish`, or \
                 `gh release create v<version> <the .zip> <the .zip>.sha256`\n",
            );
        }
    }
    match &packaged.signed {
        Some(Ok(how)) => said.push_str(&format!("rustx: {how}\n")),
        Some(Err(why)) => said.push_str(&format!("rustx: {why}\n")),
        None => {}
    }
    for artifact in &packaged.installer.artifacts {
        let size = std::fs::metadata(artifact).map(|it| it.len()).unwrap_or(0);
        said.push_str(&format!(
            "rustx: {} ({:.1} MB)\n",
            artifact.display(),
            size as f64 / 1_048_576.0
        ));
    }
    // Every note that is not just the path of something listed above.
    for note in &packaged.installer.notes {
        if packaged
            .installer
            .artifacts
            .iter()
            .any(|artifact| note.starts_with(&artifact.display().to_string()))
        {
            continue;
        }
        said.push_str(&format!("rustx: {note}\n"));
    }
    said.push_str(
        "rustx: the folder is the application, the installer beside it is what a user \
         double-clicks, and the .zip is what the updater downloads.\n",
    );
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a package is allowed to hold: this application's binary. A
    /// workspace builds every binary into one directory, and "everything
    /// that is not cargo's own" shipped another application's `.exe`.
    #[test]
    fn a_package_holds_this_applications_binary_and_nothing_else() {
        let ours = "mon-app.exe";
        assert!(build::runtime_file("mon-app.exe", ours));
        for named in [
            "rustx.exe",
            "another-app.exe",
            "libcef.dll",
            "resources.pak",
            "mon-app.d",
        ] {
            assert!(
                !build::runtime_file(named, ours),
                "{named} was shipped and nothing reads it"
            );
        }
    }

    /// The one piece of the macOS bundle that can be checked from a
    /// machine that is not a Mac: where each gathered name lands.
    #[test]
    fn a_bundle_puts_the_binary_and_the_assets_in_macos() {
        let mut gathered = vec![
            ("counter".to_string(), PathBuf::from("/b/counter")),
            ("assets/index.html".to_string(), PathBuf::from("/b/y")),
        ];
        in_a_bundle(&mut gathered, "My App", "counter");
        let names: Vec<&str> = gathered.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "My App.app/Contents/MacOS/counter",
                "My App.app/Contents/MacOS/assets/index.html"
            ]
        );
    }

    #[test]
    fn a_boolean_in_a_property_list_is_a_tag_and_not_a_string() {
        let text = info_plist(&[("LSUIElement", "true"), ("CFBundleName", "A & B")]);
        assert!(text.contains("<key>LSUIElement</key>\n  <true/>"), "{text}");
        assert!(text.contains("<string>A &amp; B</string>"), "{text}");
    }

    #[test]
    fn a_name_becomes_a_folder_name() {
        assert_eq!(slug("FORGE ORG"), "forge-org");
        assert_eq!(slug("Mon App 2.0"), "mon-app-2-0");
        assert_eq!(slug("---"), "app");
    }

    #[test]
    fn json_text_is_escaped() {
        assert_eq!(quoted("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(quoted("a\nb"), "\"a\\nb\"");
    }

    /// The manifest is read by the updater, so its shape is a contract
    /// and not a convenience.
    #[test]
    fn the_manifest_names_the_release_and_every_file_in_it() {
        let directory =
            std::env::temp_dir().join(format!("rustx-package-manifest-{}", std::process::id()));
        let _ = std::fs::create_dir_all(directory.join("assets"));
        std::fs::write(directory.join("mon-app.exe"), b"binary").expect("a binary");
        std::fs::write(directory.join("assets").join("a.txt"), b"text").expect("an asset");

        let read = build::Project {
            binary: "mon-app".to_string(),
            about: crate::resources::About {
                name: "Mon App".to_string(),
                version: "1.2.3".to_string(),
                description: String::new(),
                publisher: String::new(),
            },
            icon: None,
            license: String::new(),
            permissions: Vec::new(),
        };
        let gathered = vec![
            ("mon-app.exe".to_string(), directory.join("mon-app.exe")),
            (
                "assets/a.txt".to_string(),
                directory.join("assets").join("a.txt"),
            ),
        ];

        let manifest = manifest_of(&read, &directory, &gathered).expect("a manifest");

        assert!(manifest.contains("\"version\": \"1.2.3\""), "{manifest}");
        assert!(manifest.contains("\"name\": \"Mon App\""), "{manifest}");
        assert!(manifest.contains("assets/a.txt"), "{manifest}");
        assert!(
            manifest.contains(&rustx_os::digest::sha256_hex(b"binary")),
            "the digest of the binary is in it: {manifest}"
        );
        assert!(manifest.contains("\"size\": 6"), "{manifest}");

        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The digest file is what the updater reads (`<archive>.sha256`, the
    /// first 64-character hex word): without it an update is checked
    /// against nothing but its size.
    #[test]
    fn the_archive_gets_a_digest_file_the_updater_reads() {
        let directory =
            std::env::temp_dir().join(format!("rustx-package-digest-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&directory);
        let archive = directory.join("mon-app-1.2.3-linux.zip");
        std::fs::write(&archive, b"zip bytes").expect("an archive");

        let path = write_digest(&archive).expect("a digest file");

        assert_eq!(path, directory.join("mon-app-1.2.3-linux.zip.sha256"));
        assert_eq!(
            std::fs::read_to_string(&path).expect("written"),
            format!(
                "{}  mon-app-1.2.3-linux.zip\n",
                rustx_os::digest::sha256_hex(b"zip bytes")
            )
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The processor is in the name, in the words the updater reads back.
    #[test]
    fn the_archive_name_says_the_system_and_the_processor() {
        assert_eq!(
            release_name("mon-app", "1.2.3", "linux", "aarch64"),
            "mon-app-1.2.3-linux-aarch64"
        );
        assert_eq!(
            release_name(
                "mon-app",
                "1.2.3",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
            format!(
                "mon-app-1.2.3-{}-{}",
                std::env::consts::OS,
                std::env::consts::ARCH
            )
        );
    }

    /// `--publish` is one `gh` command: create the release with both files,
    /// or add both to the release of that tag when it exists.
    #[test]
    fn publishing_creates_the_release_or_adds_to_it() {
        let files = [
            PathBuf::from("dist/a-1.0.0-linux-x86_64.zip"),
            PathBuf::from("dist/a-1.0.0-linux-x86_64.zip.sha256"),
        ];
        assert_eq!(
            publish_arguments("1.0.0", &files, false),
            [
                "release",
                "create",
                "v1.0.0",
                "dist/a-1.0.0-linux-x86_64.zip",
                "dist/a-1.0.0-linux-x86_64.zip.sha256",
                "--title",
                "v1.0.0",
                "--notes",
                "Version 1.0.0.",
            ]
        );
        assert_eq!(
            publish_arguments("v1.0.0", &files, true),
            [
                "release",
                "upload",
                "v1.0.0",
                "dist/a-1.0.0-linux-x86_64.zip",
                "dist/a-1.0.0-linux-x86_64.zip.sha256",
                "--clobber",
            ]
        );
    }

    #[test]
    fn nothing_is_signed_unless_the_environment_asks() {
        // The default case, and the one that must stay silent: an
        // unsigned build is normal.
        if std::env::var_os("RUSTX_SIGN_PFX").is_none()
            && std::env::var_os("RUSTX_SIGN_SUBJECT").is_none()
        {
            assert!(sign(Path::new("nothing.exe")).is_none());
        }
    }
}

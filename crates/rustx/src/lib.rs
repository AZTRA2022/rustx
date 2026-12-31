//! The one crate an application depends on.
//!
//! A `main.rs` is a window's title and its size:
//!
//! ```ignore
//! use rustx::{App, Config};
//!
//! #[rustx::main]
//! fn main() -> Result<(), rustx::Error> {
//!     let app = App::new(Config::new("Console").size(800, 600))?;
//!     app.run()
//! }
//! ```
//!
//! Everything that used to be in that file is here instead: leaving a
//! sub-process before it touches anything, finding `assets/index.html`,
//! compiling the pages of `app/` into the binary, and handing the
//! router the table the build script wrote. None of it varies between
//! applications, so none of it is an application's to write.
//!
//! Nothing here hides anything: every line the attribute adds is
//! ordinary code that could have been written by hand, which is what
//! lets an application that outgrows this reach for `rustx_engine`
//! directly and keep going.
#![warn(missing_docs)]

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

pub use rustx_macros::{ToValue, main};

// The two crates the compiler's generated code names —
// `rustx_dom::Element`, `crate::rustx_engine::task::spawn`. They come through
// the facade so that an application declares one crate in its
// `Cargo.toml`, which is what the documentation promises. Nothing for
// the developer to write: `#[rustx::main]`'s prelude imports them.
#[doc(hidden)]
pub use rustx_dom;
// Named `rustx_engine` still: the compiler's generated code writes that path.
#[doc(hidden)]
pub use rustx_runtime as rustx_engine;

/// The rest of the runtime, for an application that wants more than
/// time: `rustx::tokio::sync`, `rustx::tokio::select!`.
pub use tokio;
/// What an `await` waits on.
///
/// `rustx::time::sleep(…)`, and everything tokio calls time. A page
/// does not name tokio in its `Cargo.toml`: it is the same runtime its
/// `task(async { … })` blocks run on, and two tokios in one process
/// would be two reactors with the timers in only one of them.
pub use tokio::time;

pub use rustx_dom::value::{ToValue, record};
pub use rustx_dom::{
    AttributeValue, Element, Event, Handler, IntoElement, Key, TagElement, Value, into_element,
    route, state, store, value, virtual_list,
};
pub use rustx_os::OsError;
/// What touches the machine rather than the page: the clipboard, file
/// dialogs, the devices, the system tray, notifications, the keychain,
/// the screens, the speaker. Each of them says, before it is asked for
/// anything, whether this platform can do it.
///
/// Every system module is here under its own short name except three,
/// which stay behind `rustx::os::` for a reason: `os::window`, because
/// `rustx::window` is what the page commands; `os::blocking` and
/// `os::patience`, which are for the code that calls these modules
/// rather than for a page.
pub use rustx_os::{
    about, attention, audio, autostart, bluetooth, capture, clipboard, color, devices, dialog,
    drag, instance, net, notify, print, screen, secret, shell, shortcut, system, terminal, tray,
};
// Screen recording is `rustx::os::record`, not re-exported here:
// `rustx::record(…)` is the `Value` builder, older and used by pages.

/// The layer that talks to the system, in full.
///
/// The modules above exist so that a page can write
/// `rustx::clipboard::text()` with nothing imported. `rustx::os` is for
/// the rest: `os::window`, which holds the window's handle and cannot
/// be called `rustx::window` — that name belongs to what the **page**
/// commands, and two things cannot carry one name.
pub use rustx_os as os;

pub use crate::rustx_engine::{
    Document, DomError, NativeError, Node, PostError, Poster, dropped, files, foreign, mount,
    mount_at_id, on_context_created, on_frame, poster, register_async_native, register_native,
    render, router, task, window,
};

/// Pixels a task hands to the window, shown by
/// `<img src={rustx::frame::url("name")}>` without encoding or decoding
/// a picture: a camera preview, a decoded video (native engine).
pub use crate::rustx_engine::pictures as frame;

pub mod menu;
pub mod setup;
pub mod style;

/// `<Viewport3D>`: a surface in the page the application draws with wgpu
/// (`features = ["viewport3d"]`, native engine).
///
/// ```ignore
/// rustx::viewport3d::on_frame("model", |frame| {
///     let gpu = rustx::viewport3d::gpu().unwrap();
///     // Make a texture of frame.width x frame.height when the size changed
///     // (format FORMAT, usages USAGES), register it once, draw into it.
/// });
/// rustx::viewport3d::set_continuous("model", true);
/// ```
#[cfg(feature = "viewport3d")]
pub mod viewport3d {
    pub use rustx_native::viewport3d::{
        FORMAT, Frame, Gpu, Input, Keys, PixelsError, PointerKind, TextureError, USAGES, gpu,
        gpu_error, on_frame, on_input, read_back, register_texture, request_redraw, set_continuous,
        set_pixels, unregister_texture, wgpu,
    };
}

/// Where this application keeps its own files, and what it writes
/// there.
///
/// The same functions as [`rustx::os::data`](rustx_os::data), with the
/// application's name already filled in -- which is the whole
/// difference: `rustx::data::write("settings.json", …)` is what a page
/// writes, and the folder it lands in is named after
/// `Config::new("…")`.
///
/// ```ignore
/// let seen = rustx::data::read_text("seen.json")?.unwrap_or_default();
/// rustx::data::write_text("seen.json", &fresh)?;
/// ```
///
/// This is what `localStorage` is for on the web and what
/// `app.getPath("userData")` is for in Electron. It is not the
/// engine's profile folder: that one belongs to Chromium, and an
/// application that writes in it is one Chromium may clear.
pub mod data {
    use std::path::PathBuf;

    use rustx_os::OsError;

    /// The name the folder is under: the application's own, as
    /// `Config::new` was given it.
    ///
    /// Before `App::new`, an application (`#[rustx::main]`) has no name
    /// yet, and the folder would be another one than after: refused, so a
    /// setting is not written where the application will never read it.
    /// A program without `#[rustx::main]` (a test, a tool) has the folder
    /// `rustx-app`, the same one every time.
    fn app() -> Result<String, OsError> {
        crate::folder_name()
    }

    /// What the user would mind losing.
    ///
    /// ```no_run
    /// let folder = rustx::data::directory()?;
    /// println!("settings live in {}", folder.display());
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn directory() -> Result<PathBuf, OsError> {
        rustx_os::data::directory(&app()?)
    }

    /// What can be deleted at any moment.
    ///
    /// ```no_run
    /// let thumbnails = rustx::data::cache()?.join("thumbnails");
    /// std::fs::create_dir_all(&thumbnails).ok();
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn cache() -> Result<PathBuf, OsError> {
        rustx_os::data::cache(&app()?)
    }

    /// Where to write what somebody will be asked to send.
    ///
    /// ```no_run
    /// let log = rustx::data::logs()?.join("today.log");
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn logs() -> Result<PathBuf, OsError> {
        rustx_os::data::logs(&app()?)
    }

    /// The path of one file in [`directory`], without touching it.
    ///
    /// ```no_run
    /// let settings = rustx::data::path("settings.json")?;
    /// let exists = settings.exists();
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn path(name: &str) -> Result<PathBuf, OsError> {
        rustx_os::data::path(&app()?, name)
    }

    /// The bytes of a file, or `None` when it has never been written.
    ///
    /// ```no_run
    /// let bytes = rustx::data::read("avatar.png")?.unwrap_or_default();
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn read(name: &str) -> Result<Option<Vec<u8>>, OsError> {
        rustx_os::data::read(&app()?, name)
    }

    /// The same, as text.
    ///
    /// ```no_run
    /// let seen = rustx::data::read_text("seen.json")?.unwrap_or_else(|| "[]".to_string());
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn read_text(name: &str) -> Result<Option<String>, OsError> {
        rustx_os::data::read_text(&app()?, name)
    }

    /// Write a file, whole or not at all.
    ///
    /// ```no_run
    /// rustx::data::write("avatar.png", &[0x89, b'P', b'N', b'G'])?;
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn write(name: &str, bytes: &[u8]) -> Result<(), OsError> {
        rustx_os::data::write(&app()?, name, bytes)
    }

    /// The same, from text.
    ///
    /// ```no_run
    /// rustx::data::write_text("settings.json", r#"{"theme":"dark"}"#)?;
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn write_text(name: &str, text: &str) -> Result<(), OsError> {
        rustx_os::data::write_text(&app()?, name, text)
    }

    /// Forget a file. One that was never written is not an error.
    ///
    /// ```no_run
    /// rustx::data::remove("draft.txt")?;
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn remove(name: &str) -> Result<(), OsError> {
        rustx_os::data::remove(&app()?, name)
    }

    /// What this application has saved, by name.
    ///
    /// ```no_run
    /// for name in rustx::data::list()? {
    ///     println!("{name}");
    /// }
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn list() -> Result<Vec<String>, OsError> {
        rustx_os::data::list(&app()?)
    }
}

/// Updating the application from its own release page.
///
/// [`rustx::os::update`](rustx_os::update) with the application's name
/// filled in, and `current` read from the crate that is running rather
/// than passed in -- which is the one thing the facade can do and the
/// layer below it cannot.
///
/// ```ignore
/// // In a handler, or a task: it reaches the network.
/// match rustx::update::from_github("aztra/mon-app")? {
///     rustx::update::Outcome::UpToDate => note = "up to date".to_string(),
///     rustx::update::Outcome::Installed(release) => {
///         note = format!("{} is installed. Restart to use it.", release.version);
///     }
/// }
/// ```
///
/// Nothing here happens on its own, and nothing restarts the
/// application for you: when it is safe to restart is a question about
/// unsaved work, which only the application can answer.
/// [`update::restart`] does it when the answer is yes.
pub mod update {
    use rustx_os::OsError;
    pub use rustx_os::update::{Outcome, Release, clean, restart};

    fn app() -> Result<String, OsError> {
        crate::folder_name()
    }

    /// The version this build says it is -- `Config::version(…)`, which
    /// `rustx build` also stamps into the binary.
    fn running() -> String {
        crate::rustx_engine::window::about().version
    }

    /// Is there a newer release than the one running?
    ///
    /// `repository` is `owner/name`, as the address bar writes it. The
    /// answer is `None` both when the newest release is this one and
    /// when it has no archive for this machine.
    ///
    /// ```no_run
    /// // In a task: it reaches the network.
    /// if let Some(release) = rustx::update::newest("owner/app")? {
    ///     println!("{} is out", release.version);
    /// }
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn newest(repository: &str) -> Result<Option<Release>, OsError> {
        let Some(release) = rustx_os::update::latest(repository, &app()?)? else {
            return Ok(None);
        };
        Ok(release.is_newer_than(&running()).then_some(release))
    }

    /// Check, download and install -- and do nothing at all when there
    /// is nothing newer.
    ///
    /// It blocks: it talks to a release page and may move three hundred
    /// megabytes. In a page that means inside a `task(…)` or an
    /// `async` block, like every other piece of work that waits.
    ///
    /// ```no_run
    /// // In a task: it blocks while it downloads.
    /// match rustx::update::from_github("owner/app")? {
    ///     rustx::update::Outcome::UpToDate => println!("up to date"),
    ///     rustx::update::Outcome::Installed(release) => println!("{} installed", release.version),
    /// }
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn from_github(repository: &str) -> Result<Outcome, OsError> {
        rustx_os::update::from_github(repository, &app()?, &running(), &mut |_, _| {})
    }

    /// The same, with the bytes so far and the bytes expected handed to
    /// `progress` as the download lands -- which is what a page draws a
    /// bar from. It is called on the thread that called this, so the
    /// number crosses to the screen the way everything else does: by
    /// being posted.
    ///
    /// ```no_run
    /// let outcome = rustx::update::from_github_watching("owner/app", &mut |got, total| {
    ///     println!("{got} of {total} bytes");
    /// })?;
    /// # Ok::<(), rustx::OsError>(())
    /// ```
    pub fn from_github_watching(
        repository: &str,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Outcome, OsError> {
        rustx_os::update::from_github(repository, &app()?, &running(), progress)
    }
}

/// The default screens, as elements, for an application that wants one inside
/// its own layout: Next.js's `notFound()`, `forbidden()`, `unauthorized()` and
/// its error page.
///
/// ```no_run
/// // A page that refuses a visitor shows the application's own screen.
/// fn admin(allowed: bool) -> rustx::Element {
///     if !allowed {
///         return rustx::screens::forbidden();
///     }
///     rustx::Element::Text("Welcome".into())
/// }
/// ```
pub mod screens {
    pub use crate::rustx_engine::router::{
        error_screen, forbidden_screen as forbidden, not_found_screen as not_found,
        unauthorized_screen as unauthorized,
    };
}

/// What can go wrong while an application starts.
///
/// ```no_run
/// fn main() -> Result<(), rustx::Error> {
///     rustx::App::new(rustx::Config::new("Console"))?.run()
/// }
/// ```
pub type Error = crate::rustx_engine::EngineError;

/// A component of the application, by the name it was written with.
///
/// Written by `#[rustx::main]`, one per component the pages declare:
///
/// ```
/// fn greeting() -> rustx::Element {
///     rustx::Element::Text("Hello".into())
/// }
/// let named: rustx::NamedComponent = ("Greeting", greeting);
/// assert_eq!(named.0, "Greeting");
/// ```
pub type NamedComponent = (&'static str, fn() -> Element);

/// A value the pages share, by the name it was written with, read as
/// text — which is all a scenario asks for.
///
/// ```
/// fn count() -> String {
///     "3".to_string()
/// }
/// let named: rustx::NamedValue = ("count", count);
/// assert_eq!((named.1)(), "3");
/// ```
pub type NamedValue = (&'static str, fn() -> String);

thread_local! {
    /// The directory of the crate being run, as `env!` saw it there.
    static MANIFEST_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// The route table the build script wrote.
    static ROUTES: Cell<Option<&'static [route::Route]>> = const { Cell::new(None) };
    /// Every component the pages declare, for React to mount by name.
    static COMPONENTS: RefCell<Vec<NamedComponent>> =
        const { RefCell::new(Vec::new()) };
    /// Every value the pages share, by name, for a scenario to read.
    static SHARED: RefCell<Vec<NamedValue>> = const { RefCell::new(Vec::new()) };
    /// The application.s own JavaScript, bundled by the attribute.
    static BUNDLE: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// The stylesheet Tailwind wrote from the classes the pages use.
    static STYLESHEET: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// Everything under `assets/`, as the attribute read it at compile
    /// time, so that an application carries its own files rather than
    /// reading them from the folder it was built in.
    static ASSETS: Cell<&'static [Asset]> = const { Cell::new(&[]) };
    /// Where those files were put on this machine, worked out once.
    static ASSETS_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// One file of `assets/`, carried inside the executable.
///
/// The path is relative to `assets/` and always written with forward
/// slashes, because it is both a file name and a piece of a URL.
///
/// ```
/// let logo: rustx::Asset = ("images/logo.svg", b"<svg/>");
/// assert!(logo.0.starts_with("images/"));
/// ```
pub type Asset = (&'static str, &'static [u8]);

/// Wait for a future to the end, from `main`.
///
/// What `#[rustx::main]` wraps an `async fn main` in. A component never
/// waits: it is asked for the screen as it is now, and what waits is
/// written in a `task(async { … })`.
#[doc(hidden)]
pub fn block_on<T>(work: impl std::future::Future<Output = T>) -> T {
    crate::rustx_engine::runtime::block_on(work)
}

/// Said by `#[rustx::main]`, which is where `env!` reads the
/// application's own crate rather than this one.
/// Said by `#[rustx::main]` with what the crate's own `Cargo.toml` says, so the
/// About screen knows a version without `Config::version`.
/// The name `rustx::data` and `rustx::update` file things under.
pub(crate) fn folder_name() -> Result<String, OsError> {
    let named = crate::rustx_engine::window::about().name;
    if !named.is_empty() {
        return Ok(named);
    }
    if EARLY.with(|e| e.borrow().is_some()) {
        return Err(OsError::Failed(
            "rustx::data was used before App::new: its folder is named after \
             Config::new's title, which is not known yet. Call it after App::new \
             (or in a closure that runs on the first frame)"
                .to_string(),
        ));
    }
    Ok("rustx-app".to_string())
}

thread_local! {
    /// The crate's own name, said by `#[rustx::main]` before anything else.
    static EARLY: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Said by `#[rustx::main]` as the first thing `main` does: the package's
/// name, and a headless run's sandbox (`RUSTX_HEADLESS`) put in place now,
/// before the application's own code can write to the user's folders.
#[doc(hidden)]
pub fn install_early(package: &str) {
    EARLY.with(|e| *e.borrow_mut() = Some(package.to_string()));
    #[cfg(feature = "native-core")]
    if std::env::var_os("RUSTX_HEADLESS").is_some() {
        rustx_native::headless_sandbox();
    }
}

#[doc(hidden)]
pub fn install_package(version: &str, authors: &str, description: &str) {
    PACKAGE.with(|held| {
        *held.borrow_mut() = (
            version.to_string(),
            authors.split(':').next().unwrap_or_default().to_string(),
            description.to_string(),
        )
    });
}

thread_local! {
    static PACKAGE: RefCell<(String, String, String)> = const { RefCell::new((String::new(), String::new(), String::new())) };
}

#[doc(hidden)]
pub fn install_manifest_dir(directory: &str) {
    MANIFEST_DIR.with(|held| *held.borrow_mut() = Some(PathBuf::from(directory)));
}

/// Said by `#[rustx::main]`: every file under `assets/`, with its
/// contents, as they were when the application was compiled.
///
/// This is what makes a built application work anywhere. The document,
/// the JavaScript bundle, the window's icon and every image a page
/// names used to be read from the directory cargo happened to compile
/// in -- so the application ran on the machine that built it and showed
/// a blank window everywhere else. They travel inside the executable
/// now.
#[doc(hidden)]
pub fn install_assets(assets: &'static [Asset]) {
    ASSETS.with(|held| held.set(assets));
}

/// Where this application's `assets/` are, on this machine.
///
/// Three places, in this order, and the reason for the order is in
/// each:
///
/// 1. **Beside the executable.** A packaged application has its files
///    there, and so does one whose `assets/` somebody has edited after
///    shipping it -- a logo swapped for a customer, a document patched
///    on a machine that cannot rebuild. What is on disk beside the
///    program wins over what is inside it.
/// 2. **Unpacked from the executable**, into
///    `%LOCALAPPDATA%\rustx\<title>\assets` (or the system's
///    temporary folder when there is no such place). Written once and
///    then only when the bytes differ, so a start that changes nothing
///    writes nothing.
/// 3. **The directory it was compiled in**, which is what `rustx dev`
///    is: the files are right there, and reading them means an edit
///    shows up without a rebuild.
///
/// ```no_run
/// let logo = rustx::assets_dir().join("logo.png");
/// let bytes = std::fs::read(logo);
/// ```
pub fn assets_dir() -> PathBuf {
    if let Some(known) = ASSETS_DIR.with(|held| held.borrow().clone()) {
        return known;
    }
    let found = found_assets_dir();
    ASSETS_DIR.with(|held| *held.borrow_mut() = Some(found.clone()));
    found
}

fn found_assets_dir() -> PathBuf {
    // `rustx dev` serves the project's own folder, so a saved asset is what the
    // reloaded page shows. A built application has the files carried instead.
    if std::env::var_os("RUSTX_RELOAD").is_some() {
        let live = manifest_dir().join("assets");
        if live.is_dir() {
            return live;
        }
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|directory| directory.join("assets")));
    if let Some(beside) = beside
        && beside.is_dir()
    {
        return beside;
    }

    let carried = ASSETS.with(|held| held.get());
    if !carried.is_empty()
        && let Some(unpacked) = unpacked_assets(carried)
    {
        return unpacked;
    }

    manifest_dir().join("assets")
}

/// Write the carried files out, and say where they are.
///
/// Only what differs: a file whose bytes are already on disk is left
/// alone, so the folder's timestamps mean something and a start costs
/// nothing. A file that cannot be written is skipped rather than fatal
/// -- an application whose icon could not be unpacked should still open
/// its window.
fn unpacked_assets(carried: &'static [Asset]) -> Option<PathBuf> {
    let directory = unpacking_directory()?;
    for (name, bytes) in carried {
        let path = directory.join(name);
        if let Ok(already) = std::fs::read(&path)
            && already == *bytes
        {
            continue;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, bytes);
    }
    Some(directory)
}

fn unpacking_directory() -> Option<PathBuf> {
    let slug = crate::rustx_engine::window::about().name;
    let slug = slugged(if slug.is_empty() { "rustx-app" } else { &slug });
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let directory = root.join("rustx").join(slug).join("assets");
    std::fs::create_dir_all(&directory).ok()?;
    Some(directory)
}

/// A title as a folder name: lowercase, and one dash where anything
/// that is not a letter or a digit was.
fn slugged(title: &str) -> String {
    let mut out = String::new();
    for character in title.chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Said by `#[rustx::main]`, with the table the build script generated.
#[doc(hidden)]
pub fn install_routes(routes: &'static [route::Route]) {
    ROUTES.with(|held| held.set(Some(routes)));
}

/// Said by `#[rustx::main]`, with every component the pages declare.
///
/// An application does not choose which ones React may mount: a
/// component written in `app/` is a component, and a name nobody wrote
/// is an error React can catch.
#[doc(hidden)]
pub fn install_components(components: Vec<NamedComponent>) {
    COMPONENTS.with(|held| *held.borrow_mut() = components);
}

/// Said by `#[rustx::main]`, with every value the pages share.
///
/// It is what `rustx_shared("name")` answers from: a scenario reads a
/// value the page does not show without the application writing a
/// native of its own to look at its own state.
#[doc(hidden)]
pub fn install_shared_values(values: Vec<NamedValue>) {
    SHARED.with(|held| *held.borrow_mut() = values);
}

/// Said by `#[rustx::main]`, with the name of the application's own
/// JavaScript.
///
/// The attribute generated the entry point from `package.json`, bundled
/// it and put it beside the document. What goes in the page is the one
/// An application with npm components, built with the native engine and no
/// JavaScript engine, would mount them into an empty page: refused here, at
/// compile time, in the code `#[rustx::main]` writes beside `install_bundle`.
#[doc(hidden)]
#[macro_export]
#[cfg(any(feature = "js", not(feature = "native-core")))]
macro_rules! __requires_js {
    () => {};
}
#[doc(hidden)]
#[macro_export]
#[cfg(not(any(feature = "js", not(feature = "native-core"))))]
macro_rules! __requires_js {
    () => {
        compile_error!(
            "this application has npm components (package.json) and was built without a JavaScript engine: \
             add `features = [\"js\"]` to `rustx` in Cargo.toml"
        )
    };
}

/// `<script src>` the developer does not have to write — a bundle is a
/// megabyte of JavaScript, and a browser loads that from a URL.
#[doc(hidden)]
pub fn install_bundle(name: &'static str) {
    BUNDLE.with(|held| held.set(Some(name)));
}

/// Said by `#[rustx::main]`, with the stylesheet Tailwind wrote from the
/// classes the pages use.
///
/// Compiled into the binary and added to the document at startup, so a
/// page that writes `className="bg-violet-500"` is styled without the
/// application shipping a `.css` beside its executable.
#[doc(hidden)]
pub fn install_stylesheet(css: &'static str) {
    STYLESHEET.with(|held| held.set(Some(css)));
}

/// A window, and where its screens come from.
///
/// The defaults are what an application almost always wants:
/// `assets/index.html` for the document, `app` for the element the
/// screens are mounted in, `/` for the screen it opens on.
///
/// ```
/// let config = rustx::Config::new("Console")
///     .size(1200, 800)
///     .min_size(640, 480)
///     .centered()
///     .background(24, 24, 27)
///     .remember_window();
/// ```
#[derive(Clone)]
pub struct Config {
    title: String,
    width: u32,
    height: u32,
    index: Option<PathBuf>,
    host: String,
    start: String,
    not_found: Option<fn() -> Element>,
    failed: Option<fn(String) -> Element>,
    mounts: Vec<(String, fn() -> Element)>,
    hooks: Vec<std::rc::Rc<dyn Fn()>>,
    icon: Option<PathBuf>,
    about: crate::rustx_engine::window::About,
    dressing: rustx_os::window::Dressing,
    scrollbars: bool,
    plan: crate::rustx_engine::window::Plan,
    portable: bool,
    permissions: Vec<String>,
    updates: Option<String>,
    redirects: Vec<(String, String)>,
    capabilities: Option<Vec<String>>,
    /// CSS the application wrote in Rust (`font`, `stylesheet`, …), in order.
    styles: Vec<String>,
}

impl Config {
    /// A window with this title, 1024 by 768.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes");
    /// ```
    pub fn new(title: impl Into<String>) -> Self {
        let title = title.into();
        Self {
            title: title.clone(),
            width: 1024,
            height: 768,
            index: None,
            host: "app".to_string(),
            start: "/".to_string(),
            not_found: None,
            failed: None,
            mounts: Vec::new(),
            hooks: Vec::new(),
            icon: None,
            about: crate::rustx_engine::window::About {
                name: title,
                ..Default::default()
            },
            dressing: rustx_os::window::Dressing::System,
            scrollbars: true,
            styles: Vec::new(),
            plan: Default::default(),
            portable: false,
            permissions: Vec::new(),
            updates: None,
            redirects: Vec::new(),
            capabilities: None,
        }
    }

    /// The window's first size, in logical pixels.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").size(800, 600);
    /// ```
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// The application never installs itself: it runs from wherever it is.
    /// By default a binary that `rustx package` made installable shows the
    /// pages of `system/` when it is run outside its install location.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").portable();
    /// ```
    pub fn portable(mut self) -> Self {
        self.portable = true;
        self
    }

    /// The only functions the page may call (a Tauri capability file): any other
    /// native, however it was registered, is refused with a message.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").capabilities(&["save_note", "list_notes"]);
    /// ```
    pub fn capabilities(mut self, natives: &[&str]) -> Self {
        self.capabilities = Some(natives.iter().map(|n| n.to_string()).collect());
        self
    }

    /// `from` always shows the screen at `to` (the `redirects` of a Next.js config).
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").redirect("/", "/inbox");
    /// ```
    pub fn redirect(mut self, from: &str, to: &str) -> Self {
        self.redirects.push((from.to_string(), to.to_string()));
        self
    }

    /// Where releases are published, `owner/name` on GitHub: the settings screen
    /// of `system/` then offers to check for an update and install it.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").updates("owner/notes");
    /// ```
    pub fn updates(mut self, repository: &str) -> Self {
        self.updates = Some(repository.to_string());
        self
    }

    /// The permissions this application uses (`"camera"`, `"microphone"`,
    /// `"location"`, `"notifications"`, `"files"`): what the permissions
    /// screen of `system/` lists, in words, before the system asks.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").permissions(&["camera", "notifications"]);
    /// ```
    pub fn permissions(mut self, names: &[&str]) -> Self {
        self.permissions = names.iter().map(|n| n.to_string()).collect();
        self
    }

    /// Draw the page this much bigger (or smaller, below 1) than its CSS
    /// pixels, as a browser's zoom does: a design taken from a screenshot
    /// at another scale keeps its numbers.
    ///
    /// ```no_run
    /// rustx::Config::new("Fichiers").zoom(0.8)
    /// # ;
    /// ```
    pub fn zoom(mut self, zoom: f32) -> Self {
        self.plan.zoom = zoom.clamp(0.25, 4.0);
        self
    }

    /// A window the desktop shows through where the page paints nothing:
    /// no white is put behind it, and `html`/`body` with no background
    /// are see-through. Rounded corners and shadows are then the page's
    /// own (`rounded-3xl`, `shadow-2xl` on its outer box), usually with
    /// [`Config::frameless`].
    ///
    /// Needs a compositor (on X11: Xfwm, KWin, Mutter, picom… with
    /// compositing on); without one the see-through parts are black.
    /// Verified on X11; Wayland (`Argb8888`), macOS (premultiplied
    /// `CGImage`) and Windows (DWM) are built but untested on a machine.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").frameless().transparent();
    /// ```
    pub fn transparent(mut self) -> Self {
        self.plan.transparent = true;
        self
    }

    /// Ask the compositor to blur what is behind the window, the frosted
    /// glass of macOS and Windows 11. Implies [`Config::transparent`].
    /// Only KWin does it on Linux today; elsewhere the window is just
    /// transparent, and the page can lay a darker tint to stay readable.
    /// Behind the page's own boxes, `backdrop-filter: blur()` blurs the
    /// page itself on every platform.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").frameless().blur_behind();
    /// ```
    pub fn blur_behind(mut self) -> Self {
        self.plan.transparent = true;
        self.plan.blur = true;
        self
    }

    /// A colour laid over what shows through the window, under the whole
    /// page: the tint that keeps a frosted window readable. `alpha` goes
    /// from 0.0 (none) to 1.0 (opaque). Implies [`Config::transparent`].
    /// Painted by the engine, so neither `index.html` nor the page has to
    /// paint a background for it.
    ///
    /// ```no_run
    /// rustx::Config::new("Notes").frameless().blur_behind().tint(38, 40, 44, 0.62).corner_radius(28.0)
    /// # ;
    /// ```
    pub fn tint(mut self, red: u8, green: u8, blue: u8, alpha: f32) -> Self {
        self.plan.transparent = true;
        let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.plan.tint = Some((red, green, blue, alpha));
        self
    }

    /// Round the window's corners by this many logical pixels: the engine
    /// clips everything the page paints to that shape, whatever its CSS.
    /// Implies [`Config::transparent`]; usually with [`Config::frameless`].
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").frameless().corner_radius(16.0);
    /// ```
    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.plan.transparent = true;
        self.plan.corner_radius = radius.max(0.0);
        self
    }

    /// Glass, as iOS and macOS 26 draw it: what is behind the window
    /// blurred, a faint tint, a light sheen at the top and a bright rim
    /// along the edge, painted by the engine over the page. Implies
    /// [`Config::blur_behind`]; keeps a [`Config::tint`] or
    /// [`Config::corner_radius`] set before it, and gives the window
    /// 22-pixel corners and a light tint if not. Usually with
    /// [`Config::frameless`].
    ///
    /// On macOS 26 and later the system's own glass (`NSGlassEffectView`)
    /// is put behind the page; on an older macOS, Windows and KWin the
    /// blur is the system's frost. The refraction of Apple's glass (what
    /// is behind bent at the edges) is not drawn: the engine does not see
    /// the desktop behind the window. Without a compositor that blurs, the
    /// glass is a tinted pane. The sheen and rim are drawn by the native
    /// engine; the `view` engine has the blur and tint only.
    ///
    /// ```no_run
    /// rustx::Config::new("Notes").frameless().glass()
    /// # ;
    /// ```
    pub fn glass(mut self) -> Self {
        self.plan.transparent = true;
        self.plan.blur = true;
        self.plan.glass = true;
        if self.plan.tint.is_none() {
            self.plan.tint = Some((255, 255, 255, 20));
        }
        if self.plan.corner_radius == 0.0 {
            self.plan.corner_radius = 22.0;
        }
        self
    }

    /// The window will not shrink below this (logical pixels).
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").min_size(480, 320);
    /// ```
    pub fn min_size(mut self, width: u32, height: u32) -> Self {
        self.plan.min_size = Some((width, height));
        self
    }

    /// The window will not grow beyond this (logical pixels).
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").max_size(1920, 1080);
    /// ```
    pub fn max_size(mut self, width: u32, height: u32) -> Self {
        self.plan.max_size = Some((width, height));
        self
    }

    /// Whether the user can resize the window by its edges. On by default.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").size(400, 300).resizable(false);
    /// ```
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.plan.resizable = resizable;
        self
    }

    /// Open in the middle of the primary screen.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").centered();
    /// ```
    pub fn centered(mut self) -> Self {
        self.plan.centered = true;
        self
    }

    /// Open at this place (logical pixels from the top left of the desktop).
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").position(100, 80);
    /// ```
    pub fn position(mut self, x: i32, y: i32) -> Self {
        self.plan.position = Some((x, y));
        self
    }

    /// Keep the window in front of the others.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").always_on_top();
    /// ```
    pub fn always_on_top(mut self) -> Self {
        self.plan.always_on_top = true;
        self
    }

    /// Open where the user left the window: size, position, maximised.
    /// Written under the application's data folder; ignored if that place
    /// is no longer on a screen.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").remember_window();
    /// ```
    pub fn remember_window(mut self) -> Self {
        self.plan.remember = true;
        self
    }

    /// The colour behind the page while it loads, so a dark application
    /// does not open with a white flash.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").background(24, 24, 27);
    /// ```
    pub fn background(mut self, red: u8, green: u8, blue: u8) -> Self {
        self.plan.background = Some((red, green, blue));
        self
    }

    /// A window without the system's frame: no title bar, no buttons,
    /// the page draws all of it.
    ///
    /// What then has to be given back to the user, which the frame used
    /// to do: `window::drag()` on a press of the bar the page drew,
    /// `window::minimize()`, `window::maximize()` and `window::shut()`
    /// on its three buttons. Without `drag`, the window no longer
    /// moves.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").frameless();
    /// // and in the page's own title bar: onMouseDown={|_| rustx::window::drag()}
    /// ```
    pub fn frameless(mut self) -> Self {
        self.dressing = rustx_os::window::Dressing::None;
        self
    }

    /// A window that scrolls without drawing a scrollbar.
    ///
    /// Nothing stops scrolling: the wheel, the trackpad, the arrow
    /// keys, Page Down, a drag against the edge and
    /// `scrollIntoView` all work exactly as before. The bar itself is
    /// not painted, and it takes no width, so a panel that was 8
    /// pixels narrower than its neighbour because one of them
    /// overflowed lines up again.
    ///
    /// This is the look a desktop application usually wants and the
    /// one a browser does not: a document on the web says how far down
    /// it goes with a scrollbar, and an application says it with its
    /// own design — a fading edge, a thumb drawn in the page, a list
    /// that is obviously a list. The web's default is the right
    /// default, which is why this is asked for rather than assumed.
    ///
    /// The whole window, every element in it, and inside a React
    /// subtree too — one stylesheet, put in after the application's
    /// own and marked `!important`. Calling this is a more deliberate
    /// statement than any rule a component library happened to ship,
    /// so it wins over them: a `::-webkit-scrollbar { width: 8px }`
    /// three levels deep in somebody's CSS does not quietly put the
    /// bar back. An application that wants bars in one panel and not
    /// elsewhere does not call this and styles that panel itself.
    ///
    /// ```ignore
    /// rustx::Config::new("Console").frameless().without_scrollbars()
    /// ```
    pub fn without_scrollbars(mut self) -> Self {
        self.scrollbars = false;
        self
    }

    /// The whole page's font: a family installed on the machine, or one
    /// declared with [`font_face`](Self::font_face). The system's own
    /// sans-serif is the fallback.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").font("Inter");
    /// ```
    pub fn font(mut self, family: &str) -> Self {
        self.styles.push(crate::style::font_rule(family));
        self
    }

    /// The font of `code`, `pre`, `kbd` and `samp`.
    ///
    /// ```
    /// let config = rustx::Config::new("Editor").monospace_font("JetBrains Mono");
    /// ```
    pub fn monospace_font(mut self, family: &str) -> Self {
        self.styles.push(crate::style::monospace_rule(family));
        self
    }

    /// A font file of the application, under a family name: `path` is
    /// relative to `assets/`. Then [`font`](Self::font) can name it, and so
    /// can any `font-family`.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes")
    ///     .font_face("Inter", "fonts/Inter.ttf")
    ///     .font("Inter");
    /// ```
    pub fn font_face(self, family: &str, path: &str) -> Self {
        self.font_face_with(crate::style::FontFace::new(family, path))
    }

    /// A font file with its weight or style, for a family shipped as one
    /// file per weight.
    ///
    /// ```
    /// use rustx::style::FontFace;
    /// let config = rustx::Config::new("Notes")
    ///     .font_face_with(FontFace::new("Lora", "fonts/Lora-Regular.ttf").weight(400))
    ///     .font_face_with(FontFace::new("Lora", "fonts/Lora-Bold.ttf").weight(700))
    ///     .font_face_with(FontFace::new("Lora", "fonts/Lora-Italic.ttf").italic());
    /// ```
    pub fn font_face_with(mut self, face: crate::style::FontFace) -> Self {
        // First: a `@font-face` must come before the rules that use it.
        self.styles.insert(0, face.css());
        self
    }

    /// The page's text size in pixels, on `<html>`: everything in `rem`
    /// follows it.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").font_size(15.0);
    /// ```
    pub fn font_size(mut self, px: f32) -> Self {
        self.styles.push(format!("html {{ font-size: {px}px; }}"));
        self
    }

    /// A CSS variable on the whole page (`--name`), for `var(--name)` in the
    /// pages and for Tailwind's theme tokens. `name` may carry its `--`.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes")
    ///     .css_var("background", "#0b0b10")
    ///     .css_var("accent", "#7f5af0");
    /// ```
    pub fn css_var(mut self, name: &str, value: &str) -> Self {
        self.styles.push(crate::style::var_rule(name, value));
        self
    }

    /// A stylesheet, as CSS text, after the page's own and the Tailwind one.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes")
    ///     .stylesheet("button { border-radius: 8px }");
    /// ```
    pub fn stylesheet(mut self, css: impl Into<String>) -> Self {
        self.styles.push(css.into());
        self
    }

    /// A document other than `assets/index.html`.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").index("assets/main.html");
    /// ```
    pub fn index(mut self, path: impl Into<PathBuf>) -> Self {
        self.index = Some(path.into());
        self
    }

    /// The window's logo: an `.ico`, relative to the application's own
    /// directory.
    ///
    /// It goes in the title bar and in the taskbar. The *binary's* own
    /// icon — what a file manager shows before the application has even
    /// run — is a resource linked into the executable, which is the
    /// command line's work and not a library's.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").icon("assets/icon.ico");
    /// ```
    pub fn icon(mut self, path: impl Into<PathBuf>) -> Self {
        self.icon = Some(path.into());
        self
    }

    /// What the application says it is, for a window that shows it.
    ///
    /// A page reads it with `rustx_about()` rather than holding a copy
    /// of its own version: a number written twice is a number that is
    /// wrong in one of the two places.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").version(env!("CARGO_PKG_VERSION"));
    /// ```
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.about.version = version.into();
        self
    }

    /// One line about the application, for a window that shows it (the About
    /// screen of `system/`).
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").description("Notes that stay on this machine");
    /// ```
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.about.description = description.into();
        self
    }

    /// Who publishes the application, for the About and install screens.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").publisher("Example Ltd");
    /// ```
    pub fn publisher(mut self, publisher: impl Into<String>) -> Self {
        self.about.publisher = publisher.into();
        self
    }

    /// The element the screens are mounted in. `app` by default.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").host("root");
    /// ```
    pub fn host(mut self, id: impl Into<String>) -> Self {
        self.host = id.into();
        self
    }

    /// The screen the window opens on. `/` by default.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").start("/welcome");
    /// ```
    pub fn start(mut self, path: impl Into<String>) -> Self {
        self.start = path.into();
        self
    }

    /// The screen for a path nobody declared.
    ///
    /// There is one without this call — the engine's own, which says so
    /// and says where routes come from. This is for an application that
    /// wants the screen to look like the rest of it.
    ///
    /// ```
    /// fn lost() -> rustx::Element {
    ///     rustx::Element::Text("Nothing here".into())
    /// }
    /// let config = rustx::Config::new("Notes").not_found(lost);
    /// ```
    pub fn not_found(mut self, component: fn() -> Element) -> Self {
        self.not_found = Some(component);
        self
    }

    /// The screen for a page that fell over, given what it said.
    ///
    /// The last of three answers, and the first two win over it: an
    /// `error.rsx` beside a page is that page's frontier, this is the
    /// application's, and the engine's own is what an application that
    /// wrote neither is given. None of the three is a blank window,
    /// which is what a page that panicked used to leave behind.
    ///
    /// ```
    /// fn failed(reason: String) -> rustx::Element {
    ///     rustx::Element::Text(format!("Something went wrong: {reason}"))
    /// }
    /// let config = rustx::Config::new("Notes").on_error(failed);
    /// ```
    pub fn on_error(mut self, component: fn(String) -> Element) -> Self {
        self.failed = Some(component);
        self
    }

    /// Mount `component` in the element carrying this id.
    ///
    /// For an application that places its components itself rather than
    /// letting the router place its screens — a panel beside a header,
    /// each reading the same store. The mounting waits for the frame on
    /// which the element is there: a JavaScript context exists before
    /// the document's body does, and that is the framework's problem,
    /// not an application's.
    ///
    /// ```
    /// fn sidebar() -> rustx::Element {
    ///     rustx::Element::Text("Inbox".into())
    /// }
    /// let config = rustx::Config::new("Mail").mount("sidebar", sidebar);
    /// ```
    pub fn mount(mut self, id: impl Into<String>, component: fn() -> Element) -> Self {
        self.mounts.push((id.into(), component));
        self
    }

    /// Work to do when the page's JavaScript context appears — an
    /// application's own natives, the components it lets React mount.
    ///
    /// It runs in the render process, which is why it is given here and
    /// not called from `main`: by the time `main` has a window, that
    /// process has already come and gone.
    ///
    /// ```
    /// let config = rustx::Config::new("Notes").on_context_created(|| {
    ///     rustx::register_native("greet", |arguments| {
    ///         let name = arguments.first().and_then(|v| v.as_str()).unwrap_or("you");
    ///         Ok(rustx::Value::String(format!("Hello, {name}")))
    ///     });
    /// });
    /// ```
    pub fn on_context_created(mut self, hook: impl Fn() + 'static) -> Self {
        self.hooks.push(std::rc::Rc::new(hook));
        self
    }

    /// wgpu features the application's `<Viewport3D>` drawing needs, asked
    /// of the device when the window opens (it is too late after). One the
    /// adapter lacks is left out: check `rustx::viewport3d::gpu()`'s
    /// `device.features()`.
    #[cfg(feature = "viewport3d")]
    pub fn wgpu_features(self, features: rustx_native::viewport3d::wgpu::Features) -> Self {
        rustx_native::viewport3d::require(Some(features), None);
        self
    }

    /// wgpu limits for the same device, in place of wgpu's defaults (the
    /// window's painter needs the defaults at least).
    #[cfg(feature = "viewport3d")]
    pub fn wgpu_limits(self, limits: rustx_native::viewport3d::wgpu::Limits) -> Self {
        rustx_native::viewport3d::require(None, Some(limits));
        self
    }
}

/// An application whose configuration has been checked.
///
/// ```no_run
/// let app = rustx::App::new(rustx::Config::new("Console").size(800, 600))?;
/// app.run()?;
/// # Ok::<(), rustx::Error>(())
/// ```
pub struct App {
    inner: crate::rustx_engine::App,
}

impl App {
    /// Check the configuration and get the window ready: the routes and
    /// components declared, the permissions and updates, the system pages
    /// of an installable binary (`--install --silent` and `--uninstall
    /// --silent` exit here, with no window).
    ///
    /// ```no_run
    /// let app = rustx::App::new(rustx::Config::new("Console"))?;
    /// # Ok::<(), rustx::Error>(())
    /// ```
    pub fn new(config: Config) -> Result<Self, Error> {
        let routes = ROUTES.with(Cell::get);
        let components = COMPONENTS.with(|held| held.borrow().clone());
        // A binary made installable that is not installed shows its system
        // pages first; `--install --silent` and `--uninstall --silent` need no window.
        crate::setup::declare_permissions(config.permissions.clone());
        crate::setup::declare_updates(config.updates.clone());
        if config.updates.is_some() {
            // What the last update renamed out of the way, now that it is not open.
            rustx_os::update::clean();
        }
        if let Some(allowed) = &config.capabilities {
            let names: Vec<&str> = allowed.iter().map(String::as_str).collect();
            crate::rustx_engine::restrict_natives(&names);
        }
        for (from, to) in &config.redirects {
            router::redirect(from, to);
        }
        // No route table (`#[rustx::main(pages)]`) means no system pages to show.
        let mode = crate::setup::detect(config.portable || routes.is_none());
        if let Some(code) = crate::setup::silent() {
            std::process::exit(code);
        }
        let host = config.host.clone();
        let start = mode
            .page()
            .map(str::to_string)
            // `RUSTX_START=/__system/about` opens that route first: for looking at a
            // screen without navigating to it, and for tests.
            .or_else(|| std::env::var("RUSTX_START").ok())
            .unwrap_or_else(|| config.start.clone());
        // The engine brings both fallback screens; an application that
        // named one replaces that one and keeps the other.
        let screens = router::Screens {
            not_found: config
                .not_found
                .unwrap_or(router::Screens::default().not_found),
            failed: config.failed.unwrap_or(router::Screens::default().failed),
        };

        // Before anything renders: what the process this one replaced was
        // holding, when `rustx dev` is the one that started it. Nothing
        // else sets `RUSTX_CARRIED`, so outside a watching loop this is
        // one lookup and nothing more.
        crate::rustx_engine::on_context_created(carry_state);

        if let Some(routes) = routes {
            crate::rustx_engine::on_context_created(move || {
                start_router(routes, &host, &start, screens)
            });
        }
        crate::rustx_engine::on_context_created(move || {
            for (name, component) in &components {
                foreign::register_component(name, *component);
            }
        });
        crate::rustx_engine::on_context_created(install_shared_native);
        crate::rustx_engine::on_context_created(install_about_native);
        // The other half of the React boundary. An application says
        // which libraries it uses — `rustx.use({ recharts })` — and
        // writes its components in `.rsx`; the bridge between the two
        // is the framework's, so the framework brings it.
        let scrollbars = config.scrollbars;
        // What the document carries from its first frame, put there by the
        // engine itself: the Tailwind sheet, then what `Config` wrote in
        // Rust, then the hidden scrollbars. A `.rsx`-only window runs no
        // JavaScript, so nothing else would put them there.
        {
            let mut sheets: Vec<String> = Vec::new();
            if let Some(css) = STYLESHEET.with(Cell::get) {
                sheets.push(css.to_string());
            }
            sheets.extend(config.styles.iter().cloned());
            if !scrollbars {
                sheets.push(crate::style::HIDDEN_SCROLLBARS.to_string());
            }
            for css in &sheets {
                #[cfg(feature = "native-core")]
                rustx_native::add_stylesheet(css);
                #[cfg(feature = "view")]
                if Some(css.as_str()) != STYLESHEET.with(Cell::get) {
                    rustx_view::add_stylesheet(css);
                }
            }
            let _ = &sheets;
        }
        crate::rustx_engine::on_context_created(move || {
            crate::rustx_engine::inject("react-runtime", include_str!("../assets/runtime.js"));
            // And the application's own libraries, after the runtime
            // that reads them. Both go in through the frame, in order.
            if let Some(name) = BUNDLE.with(Cell::get) {
                crate::rustx_engine::inject(
                    "app-bundle",
                    &format!(
                        "(() => {{ const put = () => {{ \r
                         if (!document.head) {{ setTimeout(put, 16); return; }} \r
                         const script = document.createElement('script'); \r
                         script.id = 'rustx-bundle'; script.src = {}; \r
                         document.head.appendChild(script); }}; put(); }})();",
                        javascript_string(name)
                    ),
                );
            }
            // And the stylesheet, as a `<style>` the document did not
            // have to name either. JavaScript puts it there because
            // that is what the engine can put in a page.
            if let Some(css) = STYLESHEET.with(Cell::get) {
                crate::rustx_engine::inject(
                    "app-stylesheet",
                    &format!(
                        // Waited for, not assumed: what the engine puts
                        // in a page runs when the JavaScript context is
                        // created, and a context exists before the
                        // document's `<head>` does. Waited for on a
                        // timer, not on a frame: a window whose
                        // compositor produces no frames never calls
                        // `requestAnimationFrame` back, and the page
                        // would have no stylesheet for ever.
                        "(() => {{ const css = {}; const put = () => {{ \
                         if (!document.head) {{ setTimeout(put, 16); return; }} \
                         if (document.getElementById('rustx-stylesheet')) return; \
                         const sheet = document.createElement('style'); \
                         sheet.id = 'rustx-stylesheet'; sheet.textContent = css; \
                         document.head.appendChild(sheet); }}; put(); }})();",
                        javascript_string(css)
                    ),
                );
            }
            // And the scrollbars, hidden if the application asked for
            // that — last, so that a page which styles
            // `::-webkit-scrollbar` on purpose is not overruled by a
            // sheet it did not write.
            if !scrollbars {
                crate::rustx_engine::inject("app-scrollbars", &hidden_scrollbars());
            }
        });
        for (id, component) in config.mounts {
            crate::rustx_engine::on_context_created(move || {
                mount_when_ready(id.clone(), component)
            });
        }
        for hook in config.hooks {
            crate::rustx_engine::on_context_created(move || hook());
        }

        // The window's own logo and what the application says it is.
        // Declared before the sub-processes leave, because the render
        // process answers `rustx_about()` and it never comes back here.
        crate::rustx_engine::window::plan(config.plan.clone());
        crate::rustx_engine::window::set_frameless(
            config.dressing == rustx_os::window::Dressing::None,
        );
        let mut about = config.about;
        // What Config did not say, Cargo.toml did.
        PACKAGE.with(|held| {
            let (version, publisher, description) = held.borrow().clone();
            if about.version.is_empty() {
                about.version = version;
            }
            if about.publisher.is_empty() {
                about.publisher = publisher;
            }
            if about.description.is_empty() {
                about.description = description;
            }
        });
        // The name first: resolving the icon unpacks the assets, into a folder
        // named after the application, and with no name yet that was
        // `rustx-app`, shared by every application and kept for the process.
        crate::rustx_engine::window::declare(None, about.clone());
        crate::rustx_engine::window::declare(
            config
                .icon
                .map(|icon| resolved_asset(&icon))
                .or_else(default_icon),
            about,
        );

        if let crate::rustx_engine::Bootstrap::Child { exit_code } =
            crate::rustx_engine::bootstrap()
        {
            std::process::exit(exit_code);
        }

        let engine_config = engine_config(
            config.title,
            config.width,
            config.height,
            config.dressing,
            config.index,
        );

        Ok(Self {
            inner: crate::rustx_engine::App::new(engine_config)?,
        })
    }

    /// Open the window and run until it closes.
    ///
    /// ```no_run
    /// rustx::App::new(rustx::Config::new("Console"))?.run()?;
    /// # Ok::<(), rustx::Error>(())
    /// ```
    pub fn run(self) -> Result<(), Error> {
        // rustx's own engine, without Blitz or Stylo.
        #[allow(unused_mut)]
        let mut own_engine = false;
        #[cfg(feature = "view")]
        {
            if let Some(css) = STYLESHEET.with(Cell::get) {
                rustx_view::add_stylesheet(css);
            }
            // With the web engine beside it (`compat`): rustx's own draws a
            // window that has no npm bundle to run.
            let engine = std::env::var("RUSTX_ENGINE");
            let own = match engine.as_deref() {
                Ok("view") => true,
                Ok("native") => false,
                _ => BUNDLE.with(Cell::get).is_none(),
            };
            if !cfg!(feature = "native-core") || own {
                rustx_view::install();
                own_engine = true;
            }
        }
        // The native engine draws the window rustx's own does not.
        #[cfg(feature = "native-core")]
        if !own_engine {
            rustx_native::install();
        }
        self.inner.run()
    }
}

/// What the engine is given: the folder to serve, the page to start on and,
/// when the assets hold none, a document served from memory.
///
/// The folder is the origin's root, so a relative `src` in a page reaches
/// its file with no `<base>`.
fn engine_config(
    title: String,
    width: u32,
    height: u32,
    dressing: rustx_os::window::Dressing,
    index: Option<PathBuf>,
) -> crate::rustx_engine::AppConfig {
    let (root, entry, document) = match index {
        Some(index) => {
            let index = resolved_asset(&index);
            let name = index
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "index.html".to_string());
            let root = index
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(assets_dir);
            (root, format!("/{name}"), None)
        }
        None => {
            let assets = assets_dir();
            let document = (!assets.join("index.html").is_file()).then(|| default_page(&title));
            (assets, "/index.html".to_string(), document)
        }
    };
    crate::rustx_engine::AppConfig {
        title,
        width,
        height,
        root,
        entry,
        document,
        dressing,
    }
}

/// The document an application that wrote none is given, with no `<base>`:
/// its assets are the root the page is served from.
fn default_page(title: &str) -> String {
    let title = title.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        "<!doctype html>\n<html>\n  <head>\n    <meta charset=\"utf-8\" />\n    \
         <title>{title}</title>\n    <style>\n      \
         :root {{ color-scheme: light dark; }}\n      \
         body {{ font-family: system-ui, sans-serif; margin: 0; }}\n    \
         </style>\n  </head>\n  <body>\n    \
         <!-- The screens go here. They are written in app/. -->\n    \
         <div id=\"app\"></div>\n  </body>\n</html>\n"
    )
}

/// The router is started on the first frame where its host element is
/// there: a JavaScript context exists before the document's body does,
/// and an application should not have to know that.
fn start_router(
    routes: &'static [route::Route],
    host: &str,
    start: &str,
    screens: router::Screens,
) {
    let host = host.to_string();
    // The screen that was open when `rustx dev` replaced the last
    // process, if there was one: a developer who saves a file while
    // looking at the third screen of a form wants the third screen of
    // the form back, not the first.
    // Dans l'ordre : la route que cette fenêtre-ci porte dans son URL
    // — c'est ainsi qu'une deuxième fenêtre apprend la sienne, et elle
    // passe devant tout le reste parce que c'est une demande explicite
    // —, puis l'écran qui était ouvert quand `rustx dev` a remplacé le
    // dernier processus, puis la route de départ de l'application.
    let start = crate::rustx_engine::window::page_asked_for()
        .or_else(rustx_dom::carried::page)
        .unwrap_or_else(|| start.to_string());
    let started = Cell::new(false);
    crate::rustx_engine::on_frame(move || {
        if started.get() {
            return;
        }
        if router::start_with(routes, &host, &start, screens).is_ok() {
            started.set(true);
        }
    });
}

/// Read what `rustx dev` carried over, when it is `rustx dev` that
/// started this process.
///
/// The file holds the values that have a name and the page that was
/// open. Nothing else in the world sets `RUSTX_CARRIED`, so a shipped
/// application never reads or writes it.
fn carry_state() {
    if let Some(file) = std::env::var_os("RUSTX_CARRIED") {
        rustx_dom::carried::carrying(std::path::Path::new(&file));
    }
}

/// A string as JavaScript would write it.
///
/// A stylesheet is full of braces, quotes and newlines, and it is going
/// into a script: everything that could end the literal early has to be
/// escaped, or a `}` in a CSS rule ends the statement instead.
fn javascript_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            '<' => out.push_str("\\u003c"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The document the screens are put in.
///
/// `assets/index.html` when the application wrote one. When it did not,
/// the obvious one: a host element, the window's title, and nothing
/// else. A new application has pages to write, and the HTML that holds
/// them is the same HTML every time — so it is not the application's to
/// write.
///
/// The written document is named after the application and the process
/// that is running it, because two applications running at once must
/// not be handed the same file. It carries a `<base href>` pointing at
/// `assets`, so a relative `src` in a page reaches the same file
/// whichever document it was.
///
/// `assets` is the folder itself, as [`assets_dir`] resolves it, and not
/// the project above it: in a shipped application there is no project,
/// and the folder may be beside the executable or unpacked out of it.
#[doc(hidden)]
pub fn document_for(assets: &Path, title: &str) -> Result<PathBuf, Error> {
    let written = assets.join("index.html");
    if written.exists() {
        return Ok(written);
    }

    let slug: String = title
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let directory = std::env::temp_dir().join(format!(
        "rustx-document-{slug}-{}-{}",
        std::process::id(),
        hash_of(assets)
    ));
    let path = directory.join("index.html");
    std::fs::create_dir_all(&directory).map_err(|_| Error::IndexNotFound(path.clone()))?;
    // `<base href>` points back at the assets folder, so a relative
    // `src` in a page reaches the same file whether this document was
    // written here or by the developer.
    std::fs::write(&path, default_document(title, assets))
        .map_err(|_| Error::IndexNotFound(path.clone()))?;
    Ok(path)
}

/// A directory as a URL a document can resolve relative paths against.
///
/// `C:\Users\me\app\assets` becomes `file:///C:/Users/me/app/assets/`.
/// The trailing slash is what makes it a directory rather than a file
/// to replace: without it, `rustx-bundle.js` would be looked for beside
/// `assets`, not inside it.
fn directory_url(directory: &Path) -> String {
    let mut url = String::from("file:///");
    for byte in directory.to_string_lossy().as_bytes() {
        match byte {
            b'\\' => url.push('/'),
            // The characters a path is allowed to hold and a URL reads
            // as something else. A space is the one that actually
            // happens — `C:\Users\Jean Pierre\…` — and a document that
            // stopped at the space looked for a bundle in a folder
            // nobody has.
            b'%' => url.push_str("%25"),
            b' ' => url.push_str("%20"),
            b'#' => url.push_str("%23"),
            b'?' => url.push_str("%3F"),
            b'\'' => url.push_str("%27"),
            b'"' => url.push_str("%22"),
            // Anything outside plain ASCII goes in as the UTF-8 bytes
            // it is, percent by percent: a path through `Développeur`
            // is a path, and pushing its bytes as `char`s would have
            // written mojibake into the URL.
            0x00..=0x20 | 0x7f..=0xff => url.push_str(&format!("%{byte:02X}")),
            _ => url.push(*byte as char),
        }
    }
    // An absolute Unix path already began with the separator, so the
    // `file:///` above would have given it four.
    while url.starts_with("file:////") {
        url.replace_range(7..8, "");
    }
    if !url.ends_with('/') {
        url.push('/');
    }
    url
}

/// Enough to tell two applications apart without naming their paths in
/// a filename.
fn hash_of(path: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

/// The stylesheet that hides every scrollbar and stops none of the
/// scrolling.
///
/// Two rules, because they are two different mechanisms and Chromium
/// honours both: `scrollbar-width: none` is the standard property, and
/// the `::-webkit-scrollbar` pseudo-element is what a page that styles
/// its own bars is written against — a sheet that sets a width there
/// would otherwise put the bar back, which is why both are `!important`
/// and why this goes in last.
///
/// `html` and `body` are named as well as `*`, because the viewport's
/// own scrollbar belongs to the document element and not to any
/// element inside it.
///
/// Put in with the same waiting as the stylesheet: a JavaScript
/// context exists before the document's `<head>` does, and a window
/// that is never composited never calls `requestAnimationFrame` back,
/// so this waits on a timer rather than on a frame.
fn hidden_scrollbars() -> String {
    const CSS: &str = crate::style::HIDDEN_SCROLLBARS;
    format!(
        "(() => {{ const css = {}; const put = () => {{ \
         if (!document.head) {{ setTimeout(put, 16); return; }} \
         if (document.getElementById('rustx-stylesheet')) return; \
         const sheet = document.createElement('style'); \
         sheet.id = 'rustx-no-scrollbars'; sheet.textContent = css; \
         document.head.appendChild(sheet); }}; put(); }})();",
        javascript_string(CSS)
    )
}

/// The document an application that wrote none is given.
///
/// With a `<base>` pointing at the application's own `assets`, because
/// this document is not written there — it goes in a directory of its
/// own under the system's temporary files, so that two applications
/// running at once are never handed the same file. Nothing else is in
/// that directory, so every relative URL in the page resolved to
/// nothing: the one the framework itself writes, `rustx-bundle.js`,
/// loaded in an application that had an `assets/index.html` and silently
/// did not in an application that had none. A page whose libraries never
/// arrived says `the page asked for \`LineChart\`, and nothing has it`,
/// which is true and tells the developer to go and look in the wrong
/// place. The `<base>` is what makes the generated document resolve
/// paths the way a document written beside the assets would.
fn default_document(title: &str, assets: &Path) -> String {
    let title = title.replace('<', "&lt;").replace('&', "&amp;");
    let base = directory_url(assets);
    format!(
        "<!doctype html>\n<html>\n  <head>\n    <meta charset=\"utf-8\" />\n    \
         <base href=\"{base}\" />\n    \
         <title>{title}</title>\n    <style>\n      \
         :root {{ color-scheme: light dark; }}\n      \
         body {{ font-family: system-ui, sans-serif; margin: 0; }}\n    \
         </style>\n  </head>\n  <body>\n    \
         <!-- The screens go here. They are written in app/. -->\n    \
         <div id=\"app\"></div>\n  </body>\n</html>\n"
    )
}

fn manifest_dir() -> PathBuf {
    MANIFEST_DIR
        .with(|held| held.borrow().clone())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Mount a component as soon as the element it goes in exists.
///
/// The same waiting the router does, for an application that places its
/// own components.
fn mount_when_ready(id: String, component: fn() -> Element) {
    let done = Cell::new(false);
    crate::rustx_engine::on_frame(move || {
        if done.get() {
            return;
        }
        if render::mount_app(component, &id).is_ok() {
            done.set(true);
        }
    });
}

/// `rustx_shared("points")` — the value the page declared under that
/// name, as text.
///
/// A scenario needs to look at state the page does not show: a count
/// after the panel that displayed it has gone, a flag a handler set.
/// Every application was writing a native of its own for that. The
/// values have names, so the framework can answer.
fn install_shared_native() {
    register_native("rustx_shared", |arguments| {
        let [Value::String(name)] = arguments else {
            return Err(NativeError::new(
                "rustx_shared takes the name a value was declared with",
            ));
        };
        let found = SHARED.with(|held| {
            held.borrow()
                .iter()
                .find(|(declared, _)| declared == name)
                .map(|(_, read)| *read)
        });
        match found {
            Some(read) => Ok(Value::String(read())),
            None => Err(NativeError::new(format!(
                "no page declares a value called `{name}` that could be shown as text"
            ))),
        }
    });
}

/// `assets/icon.ico`, when the application has one and did not say so.
///
/// The same courtesy as `assets/index.html`: a file in the obvious place
/// is a file the framework finds, and an application that wants another
/// one says which with `Config::icon`.
fn default_icon() -> Option<PathBuf> {
    let obvious = assets_dir().join("icon.ico");
    obvious.exists().then_some(obvious)
}

/// A path an application wrote in its `Config`, resolved where the
/// files actually are.
///
/// `Config::icon("assets/icon.ico")` and
/// `Config::index("assets/index.html")` are written relative to the
/// project, because that is where the developer is looking when they
/// write them. At run time `assets/` may be beside the executable or
/// unpacked out of it, so the `assets/` in front is replaced by
/// wherever `assets/` is. An absolute path is the application being
/// explicit, and is taken as it is.
fn resolved_asset(written: &Path) -> PathBuf {
    if written.is_absolute() {
        return written.to_path_buf();
    }
    let relative = written
        .strip_prefix("assets")
        .or_else(|_| written.strip_prefix("./assets"))
        .unwrap_or(written);
    let inside = assets_dir().join(relative);
    if inside.exists() {
        return inside;
    }
    manifest_dir().join(written)
}

/// `rustx_about()`: what the application says it is.
///
/// A page that shows its own version reads it from here rather than
/// holding a copy: a number written twice is a number that is wrong in
/// one of the two places.
fn install_about_native() {
    crate::rustx_engine::register_native("rustx_about", |_arguments| {
        let about = crate::rustx_engine::window::about();
        Ok(Value::Record(vec![
            ("name".to_string(), Value::String(about.name)),
            ("version".to_string(), Value::String(about.version)),
            ("description".to_string(), Value::String(about.description)),
            ("publisher".to_string(), Value::String(about.publisher)),
        ]))
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn data_before_app_new_is_refused_in_an_application() {
        // A program without `#[rustx::main]`: not refused. Its folder is the
        // declared window's or "rustx-app"; which one depends on the tests
        // that ran before on this process (the window's about is global).
        assert!(crate::folder_name().is_ok());
        // `#[rustx::main]` ran, `App::new` did not: refused, said why.
        crate::install_early("demo");
        let refused = crate::data::write_text("settings.txt", "x").unwrap_err();
        assert!(refused.to_string().contains("before App::new"), "{refused}");
        crate::EARLY.with(|e| *e.borrow_mut() = None);
    }

    use super::*;

    #[test]
    fn two_titles_unpack_into_two_folders() {
        let folder_for = |name: &str| {
            let about = crate::rustx_engine::window::About {
                name: name.into(),
                ..Default::default()
            };
            crate::rustx_engine::window::declare(None, about);
            unpacking_directory().expect("a folder")
        };
        let one = folder_for("Dernier Souffle");
        let two = folder_for("Silo");
        assert!(one.ends_with("rustx/dernier-souffle/assets"), "{one:?}");
        assert!(two.ends_with("rustx/silo/assets"), "{two:?}");
    }

    #[test]
    fn a_window_draws_its_scrollbars_unless_it_is_asked_not_to() {
        // The web's default is the right default: a document says how
        // far down it goes with a scrollbar, and only an application
        // that has drawn its own way of saying so should take it away.
        assert!(Config::new("Console").scrollbars);
        assert!(!Config::new("Console").without_scrollbars().scrollbars);
    }

    #[test]
    fn hiding_the_scrollbars_does_not_stop_the_scrolling() {
        let css = hidden_scrollbars();
        // Width and visibility, and nothing that touches `overflow`:
        // a rule that set `overflow: hidden` would hide the bar by
        // taking the scrolling away with it, which is the one thing
        // this must not do.
        assert!(css.contains("scrollbar-width"), "got {css}");
        assert!(css.contains("::-webkit-scrollbar"), "got {css}");
        assert!(
            !css.contains("overflow:"),
            "this must not stop scrolling: {css}"
        );
    }

    #[test]
    fn the_viewports_own_scrollbar_is_named_and_not_only_the_wildcard() {
        // The window's bar belongs to the document element, not to any
        // element inside it, so `*` alone would leave it drawn.
        let css = hidden_scrollbars();
        assert!(css.contains("html"), "got {css}");
        assert!(css.contains("body"), "got {css}");
    }

    #[test]
    fn the_rule_outranks_a_stylesheet_that_draws_its_own_bars() {
        // Calling `without_scrollbars` is more deliberate than a rule
        // a component library happened to ship.
        let css = hidden_scrollbars();
        assert!(css.contains("!important"), "got {css}");
    }

    #[test]
    fn the_stylesheet_waits_for_a_head_to_put_itself_in() {
        // A JavaScript context exists before the document's `<head>`
        // does, and a window nothing composites never calls
        // `requestAnimationFrame` back — so this waits on a timer.
        let css = hidden_scrollbars();
        assert!(css.contains("document.head"), "got {css}");
        assert!(css.contains("setTimeout"), "got {css}");
        assert!(!css.contains("requestAnimationFrame"), "got {css}");
    }
}

//! The window's host: what every engine shares (the configuration, the hooks,
//! the frame requests), and the webview engine itself in `host::webview` (feature
//! `webview`, on by default). Another engine plugs in through [`crate::engine`].

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

#[cfg(feature = "webview")]
mod webview;
#[cfg(feature = "webview")]
pub(crate) use webview::with_window;

#[derive(Debug, Clone)]
pub struct Config {
    pub title: String,
    pub size: (u32, u32),
    /// The folder the window's files are served from.
    pub root: PathBuf,
    /// The page loaded first, as a path: `/index.html`.
    pub entry: String,
    /// The custom protocol's name. It becomes the origin: see [`origin`].
    pub scheme: String,
    /// Origins that may load in the window. They get no native access.
    pub allow: Vec<String>,
    /// Where the webview keeps its profile. `None` lets wry choose, which
    /// on Windows is a folder next to the executable: fixed by
    /// [`default_data_dir`] for an installed application.
    pub data_dir: Option<PathBuf>,
    pub devtools: bool,
    /// What follows `#` in the first address: how a second window learns its route.
    pub fragment: Option<String>,
    /// The system's frame around the window.
    pub decorations: bool,
    /// Scripts the page runs before its own, after the interpreter.
    pub scripts: Vec<String>,
    /// A document served at `entry` and at `/` instead of a file, for an
    /// application whose assets have no `index.html`.
    pub document: Option<String>,
}

/// How long the loop waits for a frame of its own before running one: the
/// floor under work that nothing announces, such as a write a task made.
pub const FLOOR: Duration = Duration::from_millis(100);

impl Config {
    pub fn new(title: &str, root: impl Into<PathBuf>) -> Self {
        Self {
            title: title.to_string(),
            size: (900, 640),
            root: root.into(),
            entry: "/index.html".to_string(),
            scheme: "rustx".to_string(),
            allow: Vec::new(),
            data_dir: default_data_dir(title),
            devtools: cfg!(debug_assertions),
            fragment: None,
            decorations: true,
            scripts: Vec::new(),
            document: None,
        }
    }
}

/// Where a profile belongs on Windows: under the user's local app data, so
/// that an application installed in Program Files can write it. Other
/// platforms keep wry's own choice, which is already a user folder.
pub fn default_data_dir(app: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let base = std::env::var_os("LOCALAPPDATA")?;
    let safe: String = app
        .chars()
        .map(
            |c| match c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                true => c,
                false => '_',
            },
        )
        .collect();
    Some(PathBuf::from(base).join(safe).join("webview"))
}

/// The origin pages of the custom protocol have, as the webview writes
/// it: Windows serves a custom protocol as `http://<name>.localhost`, the
/// other platforms as `<name>://localhost`.
pub fn origin(scheme: &str) -> String {
    match cfg!(windows) {
        true => format!("http://{scheme}.localhost"),
        false => format!("{scheme}://localhost"),
    }
}

#[derive(Debug)]
pub struct HostError(pub String);

impl std::fmt::Display for HostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HostError {}

/// Where the process started, for the trace below. Started by the facade's
/// first statement (`bootstrap`), so unpacking the assets is on the clock.
pub(crate) fn since_start() -> std::time::Duration {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

/// What a window owes the application when it closes: what is mounted is
/// taken off, so a component's `Drop` runs (a file saved, a device let go),
/// and the async runtime stops. tao's loop never returns, so this is the
/// only moment there is. Once only, whichever way the window closes.
pub(crate) fn shut_down() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::AcqRel) {
        return;
    }
    // Every stream ends: a thread that sends to the page is told it is gone.
    crate::stream::close_all();
    crate::render::unmount_all();
    crate::runtime::stop();
}

/// A frame has been asked for and has not run yet.
static PENDING: AtomicBool = AtomicBool::new(false);

/// Ask the loop for a frame, from any thread. A burst of asks is one
/// frame: only the first sends anything.
// The returns are needed with the `webview` feature, whose code follows them.
#[allow(clippy::needless_return)]
pub fn wake() {
    if PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Some(wake) = crate::engine::waker() {
        wake();
        return;
    }
    #[cfg(feature = "webview")]
    webview::tick();
}

/// A frame asked for by [`wake`] is starting: the next ask sends again.
pub(crate) fn frame_begun() {
    PENDING.store(false, Ordering::Release);
}

/// A way to stop the loop from anywhere: it may be cloned and sent.
#[derive(Clone)]
pub struct Control(pub(crate) Arc<dyn Fn() + Send + Sync>);

impl Control {
    pub fn exit(&self) {
        (self.0)();
    }
}

/// What the host calls back, on the loop thread.
pub struct Hooks {
    /// Called once, before the loop starts, with the way to stop it.
    pub on_start: Box<dyn Fn(&Control)>,
    /// A message from the application's own page that is not one of the
    /// engine's, after the origin check.
    pub on_message: Box<dyn Fn(&str, &Control)>,
    /// A frame: drain what workers posted, then draw. By default
    /// [`crate::frame::tick`].
    pub on_tick: Box<dyn Fn()>,
    /// An address to give to the system browser. The default is
    /// [`rustx_os::shell::open_url`]; a test puts its own.
    pub open_external: Box<dyn Fn(&str)>,
}

impl Default for Hooks {
    fn default() -> Self {
        Self {
            on_start: Box::new(|_| {}),
            on_message: Box::new(|_, _| {}),
            on_tick: Box::new(crate::frame::tick),
            open_external: Box::new(|url| {
                if let Err(error) = rustx_os::shell::open_url(url) {
                    eprintln!("rustx: could not open the link: {error}");
                }
            }),
        }
    }
}

/// Open the window and run until it closes. Returns only on an error
/// before the loop starts: once it runs, closing the window ends the
/// process.
pub fn run(config: Config, hooks: Hooks) -> Result<Infallible, HostError> {
    #[cfg(feature = "webview")]
    return webview::run(config, hooks);
    #[cfg(not(feature = "webview"))]
    {
        let _ = (config, hooks);
        Err(HostError(
            "this program was built without the webview engine (rustx-webview feature `webview`) and no other engine was set".to_string(),
        ))
    }
}

/// Something for the window, to the engine that draws it.
// The return is needed with the `webview` feature, whose code follows it.
#[allow(clippy::needless_return)]
pub(crate) fn window_op(op: crate::window::WindowOp) {
    if let Some(handle) = crate::engine::window_handler() {
        return handle(op);
    }
    #[cfg(feature = "webview")]
    match op {
        crate::window::WindowOp::Order(order) => webview::order(order),
        crate::window::WindowOp::Print => webview::print(),
        op => with_window(Box::new(move |w| crate::window::on_tao(w, op))),
    }
}

/// Open the system's print dialog for the window's page.
pub(crate) fn print() {
    window_op(crate::window::WindowOp::Print);
}

/// Give the window an order, from any thread.
pub(crate) fn order(order: rustx_os::window::Order) {
    window_op(crate::window::WindowOp::Order(order));
}

/// Run `code` in the page, on the loop's thread (webview engine: the other
/// engines have no page script).
pub(crate) fn script(code: String) {
    if let Some(run) = crate::engine::script_handler() {
        return run(code);
    }
    #[cfg(feature = "webview")]
    webview::script(code);
    #[cfg(not(feature = "webview"))]
    let _ = code;
}

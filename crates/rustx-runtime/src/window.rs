//! What a window is, besides a page: its icon and what it says it is.
//!
//! The controls are orders to the engine that draws the window, so they are
//! the same on every platform. A second window is not here yet.

use rustx_os::window::Dressing;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// What an application says it is.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let about = window::about();
/// let footer = format!("{} {}", about.name, about.version);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    /// The window's title, which is also the application's name.
    pub name: String,
    /// `"0.1.0"`, as the application's own crate declares it.
    pub version: String,
    /// One line, for a window that shows one.
    pub description: String,
    /// Who publishes it.
    pub publisher: String,
}

fn declared() -> &'static Mutex<(Option<PathBuf>, About)> {
    static STATE: OnceLock<Mutex<(Option<PathBuf>, About)>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new((None, About::default())))
}

/// Said by the facade before the window opens.
pub fn declare(icon: Option<PathBuf>, about: About) {
    let mut held = declared()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *held = (icon, about);
}

/// What the application said it is.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let title = window::about().name;
/// ```
pub fn about() -> About {
    declared()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .1
        .clone()
}

/// The icon the application declared, if it declared one.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let has_icon = window::icon().is_some();
/// ```
pub fn icon() -> Option<PathBuf> {
    declared()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .0
        .clone()
}

/// What a second window is before it exists. It is a process of its own,
/// as every window was on the CEF engine, so it has its own state.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let inspector = window::open(window::What::new("inspector").titled("Inspector").size(420, 640).at("/inspect"))?;
/// # Ok::<(), rustx_runtime::EngineError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct What {
    pub name: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    /// The route it opens on.
    pub at: String,
    pub dressing: Dressing,
}

impl What {
    /// A window named `name`, titled the same, 900 by 640, on `/`.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let what = window::What::new("preview");
    /// ```
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            title: name.clone(),
            name,
            width: 900,
            height: 640,
            at: "/".to_string(),
            dressing: Dressing::System,
        }
    }
    /// The title bar's text, when it is not the name.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let what = window::What::new("preview").titled("Preview");
    /// ```
    pub fn titled(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    /// Its first size, in logical pixels.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let what = window::What::new("preview").size(640, 480);
    /// ```
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }
    /// The route it opens on.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let what = window::What::new("settings").at("/settings");
    /// ```
    pub fn at(mut self, route: impl Into<String>) -> Self {
        self.at = route.into();
        self
    }
    /// Without the system's frame: the page draws it, and [`drag`] moves the window.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let what = window::What::new("palette").frameless();
    /// ```
    pub fn frameless(mut self) -> Self {
        self.dressing = Dressing::None;
        self
    }
}

/// An open window, by name. Dropping it does not close it: a handler opens
/// one and returns. [`Window::close`] does.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let preview = window::open(window::What::new("preview"))?;
/// preview.set_title("Preview — draft");
/// preview.close();
/// # Ok::<(), rustx_runtime::EngineError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    name: String,
}

impl Window {
    /// The name it was opened with.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let preview = window::open(window::What::new("preview"))?;
    /// assert_eq!(preview.name(), "preview");
    /// # Ok::<(), rustx_runtime::EngineError>(())
    /// ```
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Send an order to the window over the pipe that links the two processes:
    /// `{"order":"title","value":"…"}`, `size` (`[w,h]`), `position` (`[x,y]`),
    /// `center`, `focus`, `show`, `hide`, `maximize`. False when it is gone.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let preview = window::open(window::What::new("preview"))?;
    /// preview.order(serde_json::json!({"order": "center"}));
    /// # Ok::<(), rustx_runtime::EngineError>(())
    /// ```
    pub fn order(&self, order: serde_json::Value) -> bool {
        use std::io::Write;
        children().with(|held| {
            let mut held = held.borrow_mut();
            let Some(child) = held.get_mut(&self.name) else {
                return false;
            };
            let Some(pipe) = child.stdin.as_mut() else {
                return false;
            };
            writeln!(pipe, "{order}").and_then(|_| pipe.flush()).is_ok()
        })
    }

    /// Change that window's title. `false` when it is gone.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let preview = window::open(window::What::new("preview"))?;
    /// let still_open = preview.set_title("Preview — 3 pages");
    /// # Ok::<(), rustx_runtime::EngineError>(())
    /// ```
    pub fn set_title(&self, title: &str) -> bool {
        self.order(serde_json::json!({"order": "title", "value": title}))
    }

    /// Resize that window (logical pixels). `false` when it is gone.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let preview = window::open(window::What::new("preview"))?;
    /// preview.set_size(800, 600);
    /// # Ok::<(), rustx_runtime::EngineError>(())
    /// ```
    pub fn set_size(&self, width: u32, height: u32) -> bool {
        self.order(serde_json::json!({"order": "size", "value": [width, height]}))
    }

    /// Move that window (logical pixels). `false` when it is gone.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let preview = window::open(window::What::new("preview"))?;
    /// preview.set_position(40, 40);
    /// # Ok::<(), rustx_runtime::EngineError>(())
    /// ```
    pub fn set_position(&self, x: i32, y: i32) -> bool {
        self.order(serde_json::json!({"order": "position", "value": [x, y]}))
    }

    /// Close the window. The process behind it ends when its pipe does.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// let preview = window::open(window::What::new("preview"))?;
    /// preview.close();
    /// # Ok::<(), rustx_runtime::EngineError>(())
    /// ```
    pub fn close(&self) {
        children().with(|held| held.borrow_mut().remove(&self.name));
    }
}

const ARGUMENT: &str = "--rustx-window=";

thread_local! {
    static CHILDREN: std::cell::RefCell<std::collections::HashMap<String, std::process::Child>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn children() -> &'static std::thread::LocalKey<
    std::cell::RefCell<std::collections::HashMap<String, std::process::Child>>,
> {
    &CHILDREN
}

static FRAMELESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Said at start-up by the facade: the first window has no system frame.
pub fn set_frameless(frameless: bool) {
    FRAMELESS.store(frameless, std::sync::atomic::Ordering::SeqCst);
}

/// Does the window have no system frame, so that a page must give back what the
/// frame did (a bar to drag, minimize, maximize, close)?
///
/// ```no_run
/// # use rustx_runtime::window;
/// let draw_own_title_bar = window::is_frameless();
/// ```
pub fn is_frameless() -> bool {
    FRAMELESS.load(std::sync::atomic::Ordering::SeqCst)
}

/// A route as the router writes it, whatever was typed.
fn route(asked: &str) -> String {
    let trimmed = asked.trim();
    match trimmed {
        "" => "/".to_string(),
        _ if trimmed.starts_with('/') => trimmed.to_string(),
        _ => format!("/{trimmed}"),
    }
}

/// Open a second window: this executable again, told what to show. It
/// stays open while the pipe on its input does, so it goes with this
/// process, and with [`Window::close`].
///
/// ```no_run
/// # use rustx_runtime::window;
/// // In a handler: onClick={|_| { let _ = window::open(window::What::new("about").at("/about")); }}
/// let about = window::open(window::What::new("about").size(360, 240).at("/about"))?;
/// # Ok::<(), rustx_runtime::EngineError>(())
/// ```
pub fn open(what: What) -> Result<Window, crate::error::EngineError> {
    let name = what.name.clone();
    if children().with(|held| {
        held.borrow_mut()
            .get_mut(&name)
            .is_some_and(|child| child.try_wait().ok().flatten().is_none())
    }) {
        return Ok(Window { name });
    }
    // A run with no window (`RUSTX_HEADLESS`) opens none either: the second
    // window is this program again, which would run the same script, open
    // its own, and so on without end.
    if std::env::var_os("RUSTX_HEADLESS").is_some() {
        eprintln!("rustx headless: would open the window {name:?}");
        return Ok(Window { name });
    }
    let spec = serde_json::json!({
        "title": what.title, "width": what.width, "height": what.height,
        "at": route(&what.at), "frameless": what.dressing == Dressing::None,
    });
    let child = std::env::current_exe()
        .and_then(|exe| {
            std::process::Command::new(exe)
                // What the first window was started with, so a scenario or a
                // report path reaches the second.
                .args(
                    std::env::args()
                        .skip(1)
                        .filter(|arg| !arg.starts_with(ARGUMENT)),
                )
                .arg(format!("{ARGUMENT}{spec}"))
                .stdin(std::process::Stdio::piped())
                .spawn()
        })
        .map_err(|error| {
            crate::error::EngineError::EngineInit(format!("could not open a window: {error}"))
        })?;
    children().with(|held| held.borrow_mut().insert(name.clone(), child));
    Ok(Window { name })
}

/// What a second window does with one line from its parent.
pub fn obey(line: &str) {
    let Ok(order) = serde_json::from_str::<serde_json::Value>(line) else {
        return;
    };
    if std::env::var_os("RUSTX_TRACE").is_some() {
        eprintln!("rustx: order obeyed: {line}");
    }
    let pair = |v: &serde_json::Value| Some((v[0].as_i64()?, v[1].as_i64()?));
    match order["order"].as_str() {
        Some("title") => set_title(order["value"].as_str().unwrap_or_default()),
        Some("size") => {
            if let Some((w, h)) = pair(&order["value"]) {
                set_size(w.max(1) as u32, h.max(1) as u32);
            }
        }
        Some("position") => {
            if let Some((x, y)) = pair(&order["value"]) {
                set_position(x as i32, y as i32);
            }
        }
        Some("center") => center(),
        Some("focus") => focus(),
        Some("show") => show(),
        Some("hide") => hide(),
        Some("maximize") => crate::host::order(rustx_os::window::Order::Spread(
            rustx_os::window::Spread::Maximized,
        )),
        _ => {}
    }
}

/// What this process was told to be, when it is a second window.
pub(crate) fn asked() -> Option<serde_json::Value> {
    static SPEC: std::sync::OnceLock<Option<serde_json::Value>> = std::sync::OnceLock::new();
    SPEC.get_or_init(|| {
        std::env::args()
            .find_map(|arg| arg.strip_prefix(ARGUMENT).map(str::to_string))
            .and_then(|text| serde_json::from_str(&text).ok())
    })
    .clone()
}

/// The route this window was opened on, when it is not the first one.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let start = window::page_asked_for().unwrap_or_else(|| "/".to_string());
/// ```
pub fn page_asked_for() -> Option<String> {
    asked()?.get("at")?.as_str().map(str::to_string)
}

// ------------------------------------------------------- absolute control

/// How the first window is made, said before it opens (see the facade's
/// `Config`). Everything here can also be changed afterwards with the setters.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub min_size: Option<(u32, u32)>,
    pub max_size: Option<(u32, u32)>,
    pub resizable: bool,
    pub centered: bool,
    /// Where to put it, in logical pixels, when it is not centred.
    pub position: Option<(i32, i32)>,
    pub always_on_top: bool,
    /// Size and position come back as the user left them: see `Config::remember_window`.
    pub remember: bool,
    /// The colour behind the page, so a dark application does not flash white.
    pub background: Option<(u8, u8, u8)>,
    /// How much bigger than its CSS pixels the page is drawn: see `Config::zoom`.
    pub zoom: f32,
    /// No white behind the page: where it paints nothing, the desktop
    /// shows. See `Config::transparent`.
    pub transparent: bool,
    /// Ask the compositor to blur what is behind: see `Config::blur_behind`.
    pub blur: bool,
    /// A colour the engine lays under the page, red, green, blue and
    /// alpha (0–255): see `Config::tint`.
    pub tint: Option<(u8, u8, u8, u8)>,
    /// The window's corners, rounded by the engine (logical pixels): see
    /// `Config::corner_radius`.
    pub corner_radius: f32,
    /// The engine paints a glass edge, a light sheen and a bright rim, over
    /// what the compositor blurs: see `Config::glass`.
    pub glass: bool,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            min_size: None,
            max_size: None,
            resizable: true,
            centered: false,
            position: None,
            always_on_top: false,
            remember: false,
            background: None,
            zoom: 1.0,
            transparent: false,
            blur: false,
            tint: None,
            corner_radius: 0.0,
            glass: false,
        }
    }
}

fn planned_cell() -> &'static Mutex<Plan> {
    static PLAN: OnceLock<Mutex<Plan>> = OnceLock::new();
    PLAN.get_or_init(|| Mutex::new(Plan::default()))
}

/// Say how the window is to be made.
pub fn plan(plan: Plan) {
    *planned_cell().lock().unwrap_or_else(|p| p.into_inner()) = plan;
}

/// How the window was asked to be made (what [`plan`] last said).
pub fn planned() -> Plan {
    planned_cell()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

/// What the window is now. Kept up to date by the loop, so it can be read from
/// any thread without asking the window.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let now = window::state();
/// let logical_width = now.width as f64 / now.scale;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct State {
    /// The window's outer position, in physical pixels.
    pub x: i32,
    pub y: i32,
    /// The page area, in physical pixels.
    pub width: u32,
    pub height: u32,
    /// The whole window, frame included, in physical pixels.
    pub outer_width: u32,
    pub outer_height: u32,
    /// Physical pixels per logical one.
    pub scale: f64,
    pub maximized: bool,
    pub minimized: bool,
    pub fullscreen: bool,
    pub focused: bool,
    pub visible: bool,
}

fn state_cell() -> &'static Mutex<State> {
    static STATE_NOW: OnceLock<Mutex<State>> = OnceLock::new();
    STATE_NOW.get_or_init(|| Mutex::new(State::default()))
}

/// Said by the engine whenever the window changes: what [`state`] answers.
#[doc(hidden)]
pub fn publish(state: State) {
    *state_cell().lock().unwrap_or_else(|p| p.into_inner()) = state;
}

/// The window as the loop last saw it.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let now = window::state();
/// if now.maximized {
///     window::restore();
/// }
/// ```
pub fn state() -> State {
    *state_cell().lock().unwrap_or_else(|p| p.into_inner())
}

/// Something to do to the window, whichever engine draws it.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowOp {
    Title(String),
    /// The page area, in logical pixels.
    Size(u32, u32),
    /// Logical pixels.
    Position(i32, i32),
    MinSize(Option<(u32, u32)>),
    MaxSize(Option<(u32, u32)>),
    Resizable(bool),
    Center,
    Focus,
    Visible(bool),
    SkipTaskbar(bool),
    ClickThrough(bool),
    /// One of the orders a page gives (`rustx_os::window::Order`).
    Order(rustx_os::window::Order),
    /// The system's print dialog for the page.
    Print,
}

fn op(op: WindowOp) {
    crate::host::window_op(op);
}

/// The page's zoom set while the window is open, as `f32` bits (0: none).
static ZOOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Draw the page this much bigger than its CSS pixels, while the window is
/// open, as a browser's zoom does (`Config::zoom` is the one it opens
/// with). Clamped to 0.25 to 4; layout follows at the next frame.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::set_zoom(1.25);
/// ```
pub fn set_zoom(zoom: f32) {
    let zoom = if zoom.is_finite() {
        zoom.clamp(0.25, 4.0)
    } else {
        1.0
    };
    ZOOM.store(zoom.to_bits(), std::sync::atomic::Ordering::Release);
    crate::host::wake();
}

/// The zoom asked with [`set_zoom`] since the engine last took it, for the
/// engine. `None` when nothing new was asked.
pub fn take_zoom() -> Option<f32> {
    let bits = ZOOM.swap(0, std::sync::atomic::Ordering::AcqRel);
    (bits != 0).then(|| f32::from_bits(bits))
}

/// Change the window's title.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::set_title("Notes — draft.md");
/// ```
pub fn set_title(title: &str) {
    op(WindowOp::Title(title.to_string()));
}
/// Resize the page area, in logical pixels.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::set_size(1024, 700);
/// ```
pub fn set_size(width: u32, height: u32) {
    // Windows applies the limits to the user's dragging, not to a size the
    // program sets: clamp here so a limit means the same everywhere.
    let (min, max) = {
        let held = planned_cell().lock().unwrap_or_else(|p| p.into_inner());
        (held.min_size, held.max_size)
    };
    let (mut width, mut height) = (width, height);
    if let Some((a, b)) = min {
        (width, height) = (width.max(a), height.max(b));
    }
    if let Some((a, b)) = max {
        (width, height) = (width.min(a), height.min(b));
    }
    op(WindowOp::Size(width, height));
}
/// Move the window, in logical pixels.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::set_position(0, 0);
/// ```
pub fn set_position(x: i32, y: i32) {
    op(WindowOp::Position(x, y));
}
/// The smallest the user may make the window (logical pixels); `None` lifts the limit.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::set_min_size(Some((480, 320)));
/// ```
pub fn set_min_size(size: Option<(u32, u32)>) {
    planned_cell()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .min_size = size;
    op(WindowOp::MinSize(size));
}
/// The largest the user may make the window (logical pixels); `None` lifts the limit.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::set_max_size(None);
/// ```
pub fn set_max_size(size: Option<(u32, u32)>) {
    planned_cell()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .max_size = size;
    op(WindowOp::MaxSize(size));
}
/// Whether the user can resize the window by its edges.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::set_resizable(false);
/// ```
pub fn set_resizable(resizable: bool) {
    op(WindowOp::Resizable(resizable));
}
/// Put the window in the middle of the screen it is on.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::center();
/// ```
pub fn center() {
    op(WindowOp::Center);
}
/// Bring it to the front and give it the keyboard.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::focus();
/// ```
pub fn focus() {
    op(WindowOp::Focus);
}
/// Show the window again after [`hide`].
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::show();
/// ```
pub fn show() {
    op(WindowOp::Visible(true));
}
/// Hide the window without closing it; [`show`] brings it back.
///
/// ```no_run
/// # use rustx_runtime::window;
/// // Close to the tray: hide on the X, show again from the tray menu.
/// window::confirm_close(|| {
///     window::hide();
///     false
/// });
/// ```
pub fn hide() {
    op(WindowOp::Visible(false));
}
/// Keep it off the taskbar (Windows and Linux).
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::skip_taskbar(true);
/// ```
pub fn skip_taskbar(skip: bool) {
    op(WindowOp::SkipTaskbar(skip));
}
/// Let mouse events through the window to what is behind it.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::click_through(true);
/// ```
pub fn click_through(through: bool) {
    op(WindowOp::ClickThrough(through));
}

/// What happened to the window.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::on_event(|event| match event {
///     window::Event::Resized { width, height } => println!("{width}×{height}"),
///     window::Event::Focused(false) => println!("lost focus"),
///     _ => {}
/// });
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// Physical pixels.
    Moved {
        x: i32,
        y: i32,
    },
    Resized {
        width: u32,
        height: u32,
    },
    Focused(bool),
    CloseRequested,
}

thread_local! {
    static LISTENERS: std::cell::RefCell<Vec<Box<dyn Fn(&Event)>>> = const { std::cell::RefCell::new(Vec::new()) };
    static GUARD: std::cell::RefCell<Option<Box<dyn Fn() -> bool>>> = const { std::cell::RefCell::new(None) };
}

/// Hear about the window moving, resizing, gaining or losing focus, and being
/// asked to close. Called on the loop's thread (the application's own).
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::on_event(|event| {
///     if let window::Event::Moved { x, y } = event {
///         println!("now at {x},{y}");
///     }
/// });
/// ```
pub fn on_event(listener: impl Fn(&Event) + 'static) {
    LISTENERS.with(|held| held.borrow_mut().push(Box::new(listener)));
}

/// Decide whether a request to close (the window's X, Alt+F4) is honoured:
/// return `false` to keep the window, to ask about unsaved work first.
/// [`shut`] and the system shutting down are not asked.
///
/// ```no_run
/// # use rustx_runtime::window;
/// let unsaved = std::rc::Rc::new(std::cell::Cell::new(true));
/// let held = unsaved.clone();
/// window::confirm_close(move || !held.get());
/// ```
pub fn confirm_close(guard: impl Fn() -> bool + 'static) {
    GUARD.with(|held| *held.borrow_mut() = Some(Box::new(guard)));
}

/// Said by the engine when the window moved, was resized or gained or lost
/// focus: what [`on_event`] hears.
#[doc(hidden)]
pub fn told(event: Event) {
    announce(event);
}

pub(crate) fn announce(event: Event) {
    LISTENERS.with(|held| held.borrow().iter().for_each(|f| f(&event)));
}

pub(crate) fn may_close() -> bool {
    GUARD.with(|held| held.borrow().as_ref().is_none_or(|guard| guard()))
}

/// Print the page this window shows, with the system's own dialog.
///
/// The engine paints the page as the window shows it and hands that
/// picture to the system (`rustx_os::print::dialog`): one page, at the
/// window's size. CSS page breaks and `@media print` are not applied, and
/// writing straight to a PDF is not here.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::print();
/// ```
pub fn print() {
    crate::host::print();
}

/// Give the window an order.
///
/// ```no_run
/// # use rustx_runtime::window;
/// window::command(rustx_os::window::Order::Drag);
/// ```
pub fn command(order: rustx_os::window::Order) {
    crate::host::order(order);
}

macro_rules! controls {
    ($($(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) => $order:expr;)*) => {
        $($(#[$doc])* pub fn $name($($arg: $ty),*) { command($order); })*
    };
}

use rustx_os::window::{Order, Spread, Switchable};

controls! {
    /// Remove the system's frame: the page draws everything, and [`drag`] moves the window.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// window::frameless();
    /// ```
    frameless() => Order::Dress(Dressing::None);
    /// Put the system's frame back.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// window::framed();
    /// ```
    framed() => Order::Dress(Dressing::System);
    /// Minimize the window to the taskbar or dock.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// window::minimize();
    /// ```
    minimize() => Order::Spread(Spread::Minimized);
    /// Fill the screen, keeping the taskbar.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// window::maximize();
    /// ```
    maximize() => Order::Spread(Spread::Maximized);
    /// Back to the size it had before it was minimized, maximized or full screen.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// window::restore();
    /// ```
    restore() => Order::Spread(Spread::Normal);
    /// The whole screen, without the taskbar.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// window::fullscreen();
    /// ```
    fullscreen() => Order::Spread(Spread::Fullscreen);
    /// Maximize, or restore when already maximized.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// // The middle button of a page-drawn title bar.
    /// window::toggle_maximize();
    /// ```
    toggle_maximize() => Order::Switch(Switchable::Maximized);
    /// Full screen, or back when already full screen.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// // onKeyDown: F11
    /// window::toggle_fullscreen();
    /// ```
    toggle_fullscreen() => Order::Switch(Switchable::Fullscreen);
    /// Keep the window in front of the others, or give it back its rank.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// window::on_top(true);
    /// ```
    on_top(above: bool) => Order::OnTop(above);
    /// Start moving the window with the mouse: call it from the press on the page's own title bar.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// // <div class="titlebar" onMouseDown={|_| window::drag()}>
    /// window::drag();
    /// ```
    drag() => Order::Drag;
    /// Close the window.
    ///
    /// ```no_run
    /// # use rustx_runtime::window;
    /// window::shut();
    /// ```
    shut() => Order::Close;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_written_the_way_the_router_writes_it() {
        assert_eq!(route(""), "/");
        assert_eq!(route("pause"), "/pause");
        assert_eq!(route(" /a/b "), "/a/b");
    }

    #[test]
    fn a_window_is_framed_until_it_says_otherwise() {
        assert_eq!(What::new("x").dressing, Dressing::System);
        assert_eq!(What::new("x").frameless().dressing, Dressing::None);
    }
}

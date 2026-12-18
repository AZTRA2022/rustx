//! The webview engine's loop: a tao event loop and a wry webview, with the
//! rules of [`crate::policy`] on every door into the host.
//!
//! Everything here runs on the thread that calls [`run`], which for tao on
//! Windows and macOS has to be the main thread of the process. Callbacks
//! are therefore not `Send`, and the state they close over can stay in
//! `Rc` and thread-locals as it does in the CEF engine.

use std::borrow::Cow;
use std::convert::Infallible;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::WindowBuilder;
use wry::http::{Response, header::CONTENT_TYPE};
use wry::{NewWindowResponse, RequestAsyncResponder, WebContext, WebViewBuilder};

use crate::assets::serve;
use crate::policy::{Navigation, Policy};

use super::{
    Config, Control, FLOOR, Hooks, HostError, PENDING, origin, shut_down, since_start, wake,
};

pub(crate) enum Command {
    Exit,
    Tick,
    /// An order for the window, carried out on the loop's thread.
    Window(rustx_os::window::Order),
    /// A script for the page, from any thread.
    Script(String),
    /// The system's print dialog for the page.
    Print,
    /// Anything at all with the window, on the loop's thread.
    Do(Box<dyn FnOnce(&tao::window::Window) + Send>),
}

/// Run `f` on the window, on the loop's thread, from any thread.
pub(crate) fn with_window(f: Box<dyn FnOnce(&tao::window::Window) + Send>) {
    let held = proxy()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(proxy) = held.as_ref() {
        let _ = proxy.send_event(Command::Do(f));
    }
}

/// The window has something to show: the first frame of the page is in, or
/// the wait for it has run out.
static SHOWN: AtomicBool = AtomicBool::new(false);

fn show_once(because: &str) {
    if !SHOWN.swap(true, Ordering::AcqRel) {
        // `RUSTX_TRACE=1`: which came first, the page or the wait.
        if std::env::var_os("RUSTX_TRACE").is_some() {
            eprintln!(
                "rustx: window shown after {} ms ({because})",
                since_start().as_millis()
            );
        }
        with_window(Box::new(|w| w.set_visible(true)));
    }
}

/// What the last snapshot saw (outer, inner as tao said it, inner as published),
/// for the correction below.
type Seen = ((u32, u32), (u32, u32), (u32, u32));
static LAST_SIZES: Mutex<Option<Seen>> = Mutex::new(None);

/// What the window is, for [`crate::window::state`].
fn snapshot(window: &tao::window::Window) {
    let position = window.outer_position().unwrap_or_default();
    let (outer, raw) = (window.outer_size(), window.inner_size());
    // tao's `inner_size` stayed at the old value after a resize on a hosted Mac
    // while the outer size moved: while tao's inner size is unchanged, the
    // published one follows the outer size's changes.
    let size = {
        let mut last = LAST_SIZES.lock().unwrap_or_else(|p| p.into_inner());
        let (outer_now, raw_now) = ((outer.width, outer.height), (raw.width, raw.height));
        let published = match *last {
            Some((was_outer, was_raw, was_published)) if was_raw == raw_now => {
                let moved = |new: u32, old: u32, was: u32| {
                    (was as i64 + new as i64 - old as i64).max(0) as u32
                };
                (
                    moved(outer_now.0, was_outer.0, was_published.0),
                    moved(outer_now.1, was_outer.1, was_published.1),
                )
            }
            _ => raw_now,
        };
        *last = Some((outer_now, raw_now, published));
        tao::dpi::PhysicalSize::new(published.0, published.1)
    };
    crate::window::publish(crate::window::State {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        outer_width: window.outer_size().width,
        outer_height: window.outer_size().height,
        scale: window.scale_factor(),
        maximized: window.is_maximized(),
        minimized: window.is_minimized(),
        fullscreen: window.fullscreen().is_some(),
        focused: window.is_focused(),
        visible: window.is_visible(),
    });
}

/// Where the size and position the user left are kept.
const STATE_FILE: &str = "window-state.json";

/// The last place and size the user left (logical pixels), when it still lands
/// on a screen that exists.
fn remembered(
    title: &str,
    event_loop: &tao::event_loop::EventLoop<Command>,
) -> Option<(i32, i32, u32, u32, bool)> {
    let text = rustx_os::data::read_text(title, STATE_FILE).ok()??;
    let saved: serde_json::Value = serde_json::from_str(&text).ok()?;
    let (x, y) = (saved["x"].as_i64()? as i32, saved["y"].as_i64()? as i32);
    let (w, h) = (saved["w"].as_u64()? as u32, saved["h"].as_u64()? as u32);
    let on_a_screen = event_loop.available_monitors().any(|m| {
        let (p, s, k) = (m.position(), m.size(), m.scale_factor());
        let (px, py) = (x as f64 * k, y as f64 * k);
        px >= p.x as f64
            && py >= p.y as f64
            && px < (p.x + s.width as i32) as f64
            && py < (p.y + s.height as i32) as f64
    });
    on_a_screen.then_some((
        x,
        y,
        w.max(200),
        h.max(150),
        saved["maximized"].as_bool().unwrap_or(false),
    ))
}

fn remember_now(title: &str, window: &tao::window::Window) {
    if window.is_minimized() || window.fullscreen().is_some() {
        return;
    }
    let scale = window.scale_factor();
    let Ok(position) = window.outer_position() else {
        return;
    };
    // The published size, not `inner_size()`: see `snapshot`.
    snapshot(window);
    let now = crate::window::state();
    let size = tao::dpi::PhysicalSize::new(now.width, now.height);
    let saved = serde_json::json!({
        "x": (position.x as f64 / scale).round() as i64, "y": (position.y as f64 / scale).round() as i64,
        "w": (size.width as f64 / scale).round() as u64, "h": (size.height as f64 / scale).round() as u64,
        "maximized": window.is_maximized(),
    });
    let _ = rustx_os::data::write_text(title, STATE_FILE, &saved.to_string());
}

/// Open the system's print dialog for the window's page.
pub(super) fn print() {
    let held = proxy()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(proxy) = held.as_ref() {
        let _ = proxy.send_event(Command::Print);
    }
}

/// Run `code` in the page, on the loop's thread.
pub(super) fn script(code: String) {
    let held = proxy()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(proxy) = held.as_ref() {
        let _ = proxy.send_event(Command::Script(code));
    }
}

/// Give the window an order, from any thread.
pub(super) fn order(order: rustx_os::window::Order) {
    let held = proxy()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(proxy) = held.as_ref() {
        let _ = proxy.send_event(Command::Window(order));
    }
}

/// What an order does to a tao window.
fn carry_out(window: &tao::window::Window, order: rustx_os::window::Order) -> bool {
    use rustx_os::window::{Dressing, Order, Spread, Switchable};
    use tao::window::Fullscreen;
    let fullscreen = |on: bool| window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
    let spread = |how: Spread| match how {
        Spread::Minimized => window.set_minimized(true),
        Spread::Maximized => {
            fullscreen(false);
            window.set_maximized(true)
        }
        Spread::Normal => {
            fullscreen(false);
            window.set_minimized(false);
            window.set_maximized(false)
        }
        Spread::Fullscreen => fullscreen(true),
    };
    match order {
        Order::Dress(dressing) => window.set_decorations(dressing == Dressing::System),
        Order::Spread(how) => spread(how),
        Order::Switch(Switchable::Maximized) => spread(if window.is_maximized() {
            Spread::Normal
        } else {
            Spread::Maximized
        }),
        Order::Switch(Switchable::Fullscreen) => fullscreen(window.fullscreen().is_none()),
        Order::OnTop(above) => window.set_always_on_top(above),
        Order::Drag => {
            if let Err(error) = window.drag_window() {
                eprintln!("rustx: could not start a drag: {error}");
            }
        }
        Order::Close => return true,
    }
    false
}

/// The loop's proxy, for whoever needs a frame from any thread.
fn proxy() -> &'static Mutex<Option<EventLoopProxy<Command>>> {
    static PROXY: OnceLock<Mutex<Option<EventLoopProxy<Command>>>> = OnceLock::new();
    PROXY.get_or_init(|| Mutex::new(None))
}

/// Send the loop a frame (what [`super::wake`] does when no other engine runs).
pub(super) fn tick() {
    let held = proxy()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(proxy) = held.as_ref() {
        let _ = proxy.send_event(Command::Tick);
    }
}

/// Open the window and run until it closes. Returns only on an error
/// before the loop starts: once it runs, closing the window ends the
/// process.
pub(super) fn run(config: Config, hooks: Hooks) -> Result<Infallible, HostError> {
    let policy = Policy::new(
        &origin(&config.scheme),
        &config.allow.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let event_loop = EventLoopBuilder::<Command>::with_user_event().build();
    let exit_proxy = event_loop.create_proxy();
    let control = Control(std::sync::Arc::new(move || {
        let _ = exit_proxy.send_event(Command::Exit);
    }));
    *proxy()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(event_loop.create_proxy());
    // `rustx dev` touches this file when only the assets changed: the page is
    // reloaded in place, and what Rust holds is mounted again on its own. Nothing
    // else in the world sets it, so a shipped application never looks.
    if let Some(file) = std::env::var_os("RUSTX_RELOAD") {
        std::thread::spawn(move || {
            let stamp = || {
                std::fs::metadata(&file)
                    .and_then(|about| about.modified())
                    .ok()
            };
            let mut seen = stamp();
            loop {
                std::thread::sleep(std::time::Duration::from_millis(150));
                let now = stamp();
                if now != seen {
                    // A write is often two (truncate, then data): settle first.
                    std::thread::sleep(std::time::Duration::from_millis(80));
                    seen = stamp();
                    script("location.reload()".to_string());
                }
            }
        });
    }
    since_start();
    let plan = crate::window::planned();
    // Built hidden and shown when the page has its first frame: no white
    // window first.
    let mut builder = WindowBuilder::new()
        .with_title(&config.title)
        .with_decorations(config.decorations)
        .with_visible(false)
        .with_resizable(plan.resizable)
        .with_always_on_top(plan.always_on_top)
        .with_inner_size(LogicalSize::new(config.size.0, config.size.1));
    if let Some((w, h)) = plan.min_size {
        builder = builder.with_min_inner_size(LogicalSize::new(w, h));
    }
    if let Some((w, h)) = plan.max_size {
        builder = builder.with_max_inner_size(LogicalSize::new(w, h));
    }
    let mut maximized = false;
    match (
        plan.remember
            .then(|| remembered(&config.title, &event_loop))
            .flatten(),
        plan.position,
    ) {
        (Some((x, y, w, h, was_maximized)), _) => {
            builder = builder
                .with_inner_size(LogicalSize::new(w, h))
                .with_position(tao::dpi::LogicalPosition::new(x, y));
            maximized = was_maximized;
        }
        (None, Some((x, y))) => {
            builder = builder.with_position(tao::dpi::LogicalPosition::new(x, y))
        }
        (None, None) if plan.centered => {
            if let Some(monitor) = event_loop.primary_monitor() {
                let k = monitor.scale_factor();
                let (m, p) = (monitor.size(), monitor.position());
                builder = builder.with_position(tao::dpi::LogicalPosition::new(
                    p.x as f64 / k + (m.width as f64 / k - config.size.0 as f64) / 2.0,
                    p.y as f64 / k + (m.height as f64 / k - config.size.1 as f64) / 2.0,
                ));
            }
        }
        _ => {}
    }
    let window = builder
        .build(&event_loop)
        .map_err(|error| HostError(format!("could not open the window: {error}")))?;
    if maximized {
        window.set_maximized(true);
    }
    // `RUSTX_SHOW_NOW=1`: no waiting for the page, to compare the two starts.
    if std::env::var_os("RUSTX_SHOW_NOW").is_some() {
        SHOWN.store(true, Ordering::Release);
        window.set_visible(true);
    }
    snapshot(&window);
    let started = Instant::now();
    let title_for_state = config.title.clone();
    let mut unsaved: Option<Instant> = None;

    let hooks = Rc::new(hooks);
    let policy = Rc::new(policy);

    let root = config.root.clone();
    let (document, entry) = (config.document.clone(), config.entry.clone());
    // The builder is made by a macro and not once: a start that fails because
    // the last process of this application still holds the profile is tried
    // again, and a builder is spent by `build`.
    macro_rules! make_builder {
        ($context:expr) => {{
            let (root, document, entry) = (root.clone(), document.clone(), entry.clone());
            let mut builder = WebViewBuilder::new_with_web_context($context)
                .with_devtools(config.devtools)
                .with_initialization_script(format!(
                    "window.__rustx_origin = {};{INTERPRETER}",
                    serde_json::json!(origin(&config.scheme))
                ))
                .with_asynchronous_custom_protocol(config.scheme.clone(), {
                    // Its own copy: wry wants this closure to be `Send + Sync`,
                    // though it only ever runs on the thread of the window.
                    let policy = std::sync::Arc::new(Policy::new(
                        &origin(&config.scheme),
                        &config.allow.iter().map(String::as_str).collect::<Vec<_>>(),
                    ));
                    // What answers at once: the page's files and the files route.
                    let from_disk = move |request: &wry::http::Request<Vec<u8>>| {
                        let path = request.uri().path();
                        if let Some(rest) = path.strip_prefix(crate::files::PATH) {
                            let header = |name: &str| {
                                request.headers().get(name).and_then(|v| v.to_str().ok())
                            };
                            let answer = crate::files::serve(
                                rest,
                                header("range"),
                                header("sec-fetch-site") == Some("cross-site"),
                            );
                            let mut response = Response::builder()
                                .status(answer.status)
                                .header(CONTENT_TYPE, answer.mime)
                                .header("Accept-Ranges", "bytes")
                                .header("X-Content-Type-Options", "nosniff");
                            if let Some(range) = answer.content_range {
                                response = response.header("Content-Range", range);
                            }
                            return response
                                .body(Cow::Owned(answer.body))
                                .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])));
                        }
                        let served = match &document {
                            Some(page) if path == "/" || path == entry => crate::assets::Served {
                                status: 200,
                                mime: "text/html; charset=utf-8",
                                body: page.clone().into_bytes(),
                            },
                            _ => serve(&root, path),
                        };
                        Response::builder()
                            .status(served.status)
                            .header(CONTENT_TYPE, served.mime)
                            .header("X-Content-Type-Options", "nosniff")
                            .body(Cow::Owned(served.body))
                            .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
                    };
                    move |_id, request, responder| {
                        let path = request.uri().path().to_string();
                        if let Some(name) = path.strip_prefix(NATIVE_PATH) {
                            return responder.respond(native(&policy, name, request));
                        }
                        if let Some(name) = path.strip_prefix(ASYNC_PATH) {
                            return native_async(&policy, name, request, responder);
                        }
                        if let Some(id) = path.strip_prefix(STREAM_PATH) {
                            return stream_route(&policy, id, &request, responder);
                        }
                        responder.respond(from_disk(&request))
                    }
                })
                .with_ipc_handler({
                    let (policy, hooks, control) =
                        (Rc::clone(&policy), Rc::clone(&hooks), control.clone());
                    move |request| {
                        let from = request.uri().to_string();
                        match policy.ipc_allowed(&from) {
                            true => handle(request.body(), &hooks, &control),
                            false => eprintln!(
                                "rustx: ignored a message from {}: only the application's own \
                         pages may call the host",
                                from.chars().take(40).collect::<String>()
                            ),
                        }
                    }
                })
                .with_drag_drop_handler(|event| {
                    if let wry::DragDropEvent::Drop { paths, .. } = event {
                        crate::dropped::landed(paths);
                        wake();
                    }
                    // The page's own `ondrop` runs as well.
                    false
                })
                .with_navigation_handler({
                    let (policy, hooks) = (Rc::clone(&policy), Rc::clone(&hooks));
                    move |url| {
                        let stays = decide(&policy, &hooks, &url);
                        // A page of the application is about to replace this one:
                        // every handle made for the old one is stale, and what was
                        // mounted on it is released, so a component's `Drop` runs.
                        if stays && policy.ipc_allowed(&url) {
                            crate::dom::page_gone();
                            crate::render::unmount_all();
                        }
                        stays
                    }
                })
                .with_new_window_req_handler({
                    let (policy, hooks) = (Rc::clone(&policy), Rc::clone(&hooks));
                    move |url, _features| {
                        // A window of its own is never opened: a page asking for
                        // one gets the system browser, or nothing.
                        decide(&policy, &hooks, &url);
                        NewWindowResponse::Deny
                    }
                })
                .with_url(format!(
                    "{}{}{}",
                    origin(&config.scheme),
                    config.entry,
                    config
                        .fragment
                        .as_deref()
                        .map(|route| format!("#{route}"))
                        .unwrap_or_default()
                ));
            if let Some((r, g, b)) = plan.background {
                builder = builder.with_background_color((r, g, b, 255));
            }
            if config.devtools {
                builder = builder
                    .with_initialization_script("window.__rustx_devtools = true;".to_string());
            }
            for script in &config.scripts {
                builder = builder.with_initialization_script(script.clone());
            }
            // The browser's own chrome is for development: reload, print, zoom, view
            // source would each break an application that is not a web page. Left on
            // only where the devtools are. The context menu stays (cut, copy, paste
            // belong to the system) and the page cancels it off text, see interpreter.
            builder = builder
                .with_hotkeys_zoom(config.devtools)
                .with_back_forward_navigation_gestures(false);
            #[cfg(windows)]
            {
                use wry::WebViewBuilderExtWindows;
                builder = builder
                    .with_browser_accelerator_keys(config.devtools)
                    .with_default_context_menus(true);
            }
            builder
        }};
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let (webview, context) = {
        let mut attempt = 0;
        loop {
            let mut context = WebContext::new(config.data_dir.clone());
            match make_builder!(&mut context).build(&window) {
                Ok(webview) => break (webview, context),
                // 0x800700AA: the previous run's browser process is still
                // letting go of the profile folder. It is a matter of a
                // moment, and a user who closes the application and opens it
                // again is the one who meets it.
                Err(error) if attempt < 200 && error.to_string().contains("800700AA") => {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(250));
                }
                Err(error) => {
                    // On Windows the usual cause is the missing runtime, and
                    // the system's answer is an HRESULT that does not say so.
                    let hint = match cfg!(windows) {
                        true => {
                            " The Microsoft Edge WebView2 Runtime may be missing or damaged: \
                             install it from developer.microsoft.com/microsoft-edge/webview2."
                        }
                        false => "",
                    };
                    return Err(HostError(format!(
                        "could not start the webview: {error}.{hint}"
                    )));
                }
            }
        }
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let (webview, context) = {
        let mut context = WebContext::new(config.data_dir.clone());
        let builder = make_builder!(&mut context);
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .ok_or_else(|| HostError("the window has no container for the webview".to_string()))?;
        let webview = builder
            .build_gtk(vbox)
            .map_err(|error| HostError(format!("could not start the webview: {error}")))?;
        (webview, context)
    };

    // This thread draws now: a call that waits, made here, says so.
    rustx_os::blocking::draws_here();
    (hooks.on_start)(&control);

    event_loop.run(move |event, _, flow| {
        // A frame at least every FLOOR, and at once when one is asked for.
        *flow = ControlFlow::WaitUntil(Instant::now() + FLOOR);
        let _ = (&window, &context);
        let frame = || {
            // What the window is, as the system settles it: a hide or a
            // maximise may not have taken effect when the order was carried out.
            snapshot(&window);
            (hooks.on_tick)();
            // One message for the whole frame, commands in the order they
            // were written.
            if let Some(commands) = crate::dom::take_ops()
                && let Err(error) =
                    webview.evaluate_script(&format!("window.__rustx.apply({commands})"))
            {
                eprintln!("rustx: could not send a frame to the page: {error}");
            }
        };
        // The first frame of the page is in, or the wait has run out.
        if !SHOWN.load(Ordering::Acquire) && started.elapsed() > Duration::from_millis(1200) {
            show_once("the page was too slow");
        }
        // What the user left is written when they have stopped moving it.
        if plan.remember && unsaved.is_some_and(|at| at.elapsed() > Duration::from_millis(500)) {
            unsaved = None;
            remember_now(&title_for_state, &window);
        }
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                crate::window::announce(crate::window::Event::CloseRequested);
                if crate::window::may_close() {
                    if plan.remember {
                        remember_now(&title_for_state, &window);
                    }
                    shut_down();
                    *flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(Command::Exit) => {
                shut_down();
                *flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => {
                snapshot(&window);
                unsaved = Some(Instant::now());
                crate::window::announce(crate::window::Event::Resized {
                    width: size.width,
                    height: size.height,
                });
            }
            Event::WindowEvent {
                event: WindowEvent::Moved(at),
                ..
            } => {
                snapshot(&window);
                unsaved = Some(Instant::now());
                crate::window::announce(crate::window::Event::Moved { x: at.x, y: at.y });
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(on),
                ..
            } => {
                snapshot(&window);
                crate::window::announce(crate::window::Event::Focused(on));
            }
            Event::UserEvent(Command::Do(job)) => {
                job(&window);
                snapshot(&window);
            }
            Event::LoopDestroyed => shut_down(),
            Event::UserEvent(Command::Print) => {
                if let Err(error) = webview.print() {
                    eprintln!("rustx: could not print: {error}");
                }
            }
            Event::UserEvent(Command::Script(code)) => {
                if let Err(error) = webview.evaluate_script(&code) {
                    eprintln!("rustx: could not answer the page: {error}");
                }
            }
            Event::UserEvent(Command::Window(asked)) => {
                if carry_out(&window, asked) {
                    shut_down();
                    *flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(Command::Tick) => {
                // Cleared first: a write the frame itself makes asks for the next one.
                PENDING.store(false, Ordering::Release);
                frame();
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => frame(),
            _ => {}
        }
    })
}

/// Where a page calls a native: a synchronous request, so the function it
/// gets back answers with a value, as it always has.
const NATIVE_PATH: &str = "/__rustx/native/";

/// Where a page calls an asynchronous native: a `fetch` the host answers
/// when the native's future is done, without the window waiting for it.
const ASYNC_PATH: &str = "/__rustx/async/";

/// Where a page reads the next chunk of a stream (`POST`), or says it is
/// done with it (`POST` with `?cancel`).
const STREAM_PATH: &str = "/__rustx/stream/";

/// Whether the request comes from a page of the application: its `Origin`, which
/// a `fetch` of WebKitGTK does not send to a custom scheme, else its `Referer`
/// (the page asked for the origin only). A page cannot set either header.
fn from_application(policy: &Policy, headers: &wry::http::HeaderMap) -> bool {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.is_empty())
    };
    policy.ipc_allowed(header("origin").or(header("referer")).unwrap_or_default())
}

/// The arguments of a call: a frame when the page sent bytes, else JSON, in
/// the address (small) or in the body. Only a page of the application may
/// call: the request says where it comes from.
fn arguments(
    policy: &Policy,
    request: wry::http::Request<Vec<u8>>,
) -> Result<Vec<crate::value::Value>, String> {
    use crate::protocol::{FRAME_TYPE, decode_frame_owned, json_to_value};
    let (request, body) = request.into_parts();
    if !from_application(policy, &request.headers) {
        return Err("only the application's own pages may call a native".to_string());
    }
    let framed = request
        .headers
        .get(CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| kind.starts_with(FRAME_TYPE));
    let value = if framed {
        decode_frame_owned(body).map_err(|error| error.to_string())?
    } else {
        // Small arguments travel in the address (`?a=`), large ones in the body.
        let text = request
            .uri
            .query()
            .and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("a=")))
            .and_then(crate::assets::percent_decoded)
            .map(Ok)
            .unwrap_or_else(|| String::from_utf8(body).map_err(|error| error.to_string()))?;
        let json = serde_json::from_str::<serde_json::Value>(&text).map_err(|e| e.to_string())?;
        json_to_value(&json, 0).map_err(|error| error.to_string())?
    };
    match value {
        crate::value::Value::List(args) => Ok(args),
        _ => Err("the arguments are not a list".to_string()),
    }
}

/// What a native answered, as the page reads it: bytes as they are
/// (`application/octet-stream`), a value with bytes in it as a frame, anything
/// else as `{"ok": value}` or `{"err": message}`, JSON in ASCII.
fn answer(outcome: Result<crate::value::Value, String>) -> Response<Cow<'static, [u8]>> {
    use crate::protocol::{FRAME_TYPE, encode_frame, holds_bytes, json_ascii, value_to_json};
    use crate::value::Value;
    let (kind, body) = match outcome {
        Ok(Value::Bytes(bytes)) => ("application/octet-stream", Ok(bytes)),
        Ok(value) if holds_bytes(&value) => (
            FRAME_TYPE,
            encode_frame(&value).map_err(|error| error.to_string()),
        ),
        Ok(value) => (
            "application/json",
            value_to_json(&value, 0)
                .map(|value| json_ascii(&serde_json::json!({ "ok": value })).into_bytes())
                .map_err(|error| error.to_string()),
        ),
        Err(message) => (
            "application/json",
            Ok(json_ascii(&serde_json::json!({ "err": message })).into_bytes()),
        ),
    };
    let (kind, body) = match body {
        Ok(body) => (kind, body),
        Err(message) => (
            "application/json",
            json_ascii(&serde_json::json!({ "err": message })).into_bytes(),
        ),
    };
    Response::builder()
        .header(CONTENT_TYPE, kind)
        .body(Cow::Owned(body))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
}

/// The page pulls the next chunk of a stream, or cancels it. The answer is
/// the chunk's bytes, `204` for the end, `409` if another pull of the same
/// stream is waiting; it is sent by whoever sends the chunk, so this returns
/// at once and the window's loop never waits.
fn stream_route(
    policy: &Policy,
    id: &str,
    request: &wry::http::Request<Vec<u8>>,
    responder: RequestAsyncResponder,
) {
    use crate::stream::Pull;
    let status = |code: u16| {
        Response::builder()
            .status(code)
            .body(Cow::Borrowed(&b""[..]))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
    };
    let Ok(id) = id.parse::<u64>() else {
        return responder.respond(status(400));
    };
    if !from_application(policy, request.headers()) {
        return responder.respond(status(403));
    }
    if request.uri().query() == Some("cancel") {
        crate::stream::cancel(id);
        return responder.respond(status(204));
    }
    crate::stream::pull(
        id,
        Box::new(move |pull| {
            responder.respond(match pull {
                Pull::Chunk(bytes) => Response::builder()
                    .header(CONTENT_TYPE, "application/octet-stream")
                    .body(Cow::Owned(bytes))
                    .unwrap_or_else(|_| status(500)),
                Pull::End => status(204),
                Pull::Busy => status(409),
            })
        }),
    );
}

/// Run a native for the page and answer it.
fn native(
    policy: &Policy,
    name: &str,
    request: wry::http::Request<Vec<u8>>,
) -> Response<Cow<'static, [u8]>> {
    let traced = std::env::var_os("RUSTX_TRACE").is_some().then(Instant::now);
    let args = arguments(policy, request);
    let read = traced.map(|started| started.elapsed());
    let outcome = args.and_then(|args| crate::renderer::call(name, &args));
    let called = traced.map(|started| started.elapsed());
    // What the native wrote to the DOM goes out with the next frame.
    wake();
    let response = answer(outcome);
    if let (Some(started), Some(read), Some(called)) = (traced, read, called) {
        eprintln!(
            "rustx: native `{name}`: arguments {read:?}, run {:?}, reply {:?} ({} bytes)",
            called - read,
            started.elapsed() - called,
            response.body().len()
        );
    }
    response
}

/// Start an asynchronous native for the page; `responder` answers when it is done.
fn native_async(
    policy: &Policy,
    name: &str,
    request: wry::http::Request<Vec<u8>>,
    responder: RequestAsyncResponder,
) {
    match arguments(policy, request) {
        Ok(args) => crate::renderer::call_async_then(name, &args, move |outcome| {
            wake();
            responder.respond(answer(outcome));
        }),
        Err(message) => responder.respond(answer(Err(message))),
    }
}

/// What the interpreter on the page is made of.
const INTERPRETER: &str = include_str!("../../assets/interpreter.js");

/// One message from the application's own page: the engine's are acted on,
/// anything else goes to the application's hook.
fn handle(body: &str, hooks: &Hooks, control: &Control) {
    use crate::protocol::{FromPage, decode};
    match decode(body) {
        Ok(FromPage::Ready { ids }) => {
            if std::env::var_os("RUSTX_TRACE").is_some() {
                eprintln!(
                    "rustx: the page is ready after {} ms",
                    since_start().as_millis()
                );
            }
            show_once("the page is ready");
            crate::dom::page_ready(ids);
            // A document that follows one the application had mounted on:
            // a reload. What was mounted goes back.
            crate::render::remount();
            wake();
        }
        Ok(FromPage::Event {
            node,
            name,
            seq,
            event,
        }) => {
            crate::mount::dispatch(node, &name, &event, seq);
            wake();
        }
        Ok(FromPage::Title { title }) => {
            if std::env::var_os("RUSTX_TRACE").is_some() {
                eprintln!("rustx: window title is now {title}");
            }
            crate::window::set_title(&title)
        }
        Ok(FromPage::Error { message }) => {
            eprintln!("rustx: the page could not run a command: {message}")
        }
        // An asynchronous native: the answer comes back as a script.
        Ok(FromPage::Call { id, name, args }) => crate::renderer::call_async(id, &name, &args),
        Ok(FromPage::Callback { id, args }) => {
            crate::foreign::called(id, &args);
            wake();
        }
        // Not one of ours: the application's own message.
        Err(_) => (hooks.on_message)(body, control),
    }
}

/// The policy's answer to an address, acted on. `true` means load it here.
fn decide(policy: &Policy, hooks: &Hooks, url: &str) -> bool {
    match policy.navigation(url) {
        Navigation::Stay => true,
        Navigation::OpenExternally => {
            (hooks.open_external)(url);
            false
        }
        Navigation::Refuse(why) => {
            eprintln!("rustx: refused to navigate: {why}");
            false
        }
    }
}

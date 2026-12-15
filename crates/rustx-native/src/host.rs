//! The window and its loop: winit through `blitz-shell`, with the rustx
//! frame run on the same thread, when the runtime asks for one.

use std::cell::RefCell;
use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::render::LeanRenderer;
use blitz_dom::{DocumentConfig, UserAgentStylesheet};
use blitz_html::HtmlDocument;
use blitz_shell::{BlitzApplication, BlitzShellProxy, WindowConfig};
use rustx_webview::host::{Config, FLOOR, Hooks, HostError};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{WindowAttributes, WindowId};

use crate::apply::NativeDoc;

/// A frame was asked for (`rustx_webview::host::wake`) and has not run.
static WANTED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The application's per-frame hook (`Hooks::on_tick`).
    static ON_TICK: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// One rustx frame on `doc`: the runtime runs, its commands are applied.
/// Returns whether the document changed.
pub(crate) fn frame(doc: &mut NativeDoc) -> bool {
    frame_with(doc, &|| {
        ON_TICK.with(|t| match t.borrow().as_ref() {
            Some(tick) => tick(),
            None => rustx_webview::frame::tick(),
        })
    })
}

/// The same with the application's per-frame hook given (headless runs).
pub(crate) fn frame_with(doc: &mut NativeDoc, tick: &dyn Fn()) -> bool {
    rustx_webview::engine::frame_begun();
    tick();
    let ops = rustx_webview::engine::take_ops();
    let mut changed = doc.apply(&ops) > 0;
    // What React was given, the window's events for it, its timers: their
    // writes are applied inside, so the document may have changed.
    let before = doc.applied;
    doc.run_js();
    changed |= doc.applied != before;
    if changed {
        if let Some(title) = doc.new_title().filter(|t| !t.is_empty()) {
            rustx_webview::window::set_title(&title);
        }
    }
    changed
}

struct Shell {
    app: BlitzApplication<LeanRenderer>,
    /// The page's element ids, sent once the window exists.
    ready: Option<Vec<String>>,
    /// Hand freed start-up memory back at the next quiet wake.
    trim_after_paint: bool,
}

impl Shell {
    fn run_frame(&mut self) {
        let mut close = false;
        for view in self.app.windows.values() {
            close |= crate::window::drain(view.window.as_ref());
        }
        if close {
            rustx_webview::engine::shut_down();
            std::process::exit(0);
        }
        for view in self.app.windows.values_mut() {
            let doc = view.downcast_doc_mut::<NativeDoc>();
            if frame(doc) {
                view.request_redraw();
            }
        }
    }
}

impl ApplicationHandler for Shell {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.app.can_create_surfaces(event_loop);
        if let Some(ids) = self.ready.take() {
            // What the interpreter's `ready` says: mount, then draw at once.
            crate::mark("window + renderer");
            rustx_webview::engine::ready(ids);
            crate::mark("page mounted");
            WANTED.store(false, Ordering::Release);
            self.run_frame();
            crate::mark("first frame applied");
            // After the first paint has run (it is on its way), not before.
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(2));
                rustx_webview::host::wake();
            });
            self.trim_after_paint = true;
        }
    }

    fn destroy_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.app.destroy_surfaces(event_loop);
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.app.proxy_wake_up(event_loop);
        if std::mem::take(&mut self.trim_after_paint) {
            crate::mark("after first paint");
            trim();
        }
        if WANTED.swap(false, Ordering::AcqRel) {
            self.run_frame();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let close = matches!(event, WindowEvent::CloseRequested);
        if close {
            if !rustx_webview::engine::close_requested() {
                return;
            }
            rustx_webview::engine::shut_down();
        }
        self.app.window_event(event_loop, window_id, event);
        // Handlers ran during the event: draw what they wrote now.
        if WANTED.swap(false, Ordering::AcqRel) {
            self.run_frame();
        }
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.app.about_to_wait(event_loop);
    }
}

/// One malloc arena and memory handed back early: the window's whole life
/// is on one thread, and a few MB is the budget.
fn lean_malloc() {
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 1);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
    }
}

/// Give back what start-up freed (parsing, the first style and layout).
fn trim() {
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0);
    }
}

pub(crate) fn run(config: Config, hooks: Hooks) -> Result<Infallible, HostError> {
    lean_malloc();
    crate::mark("start");
    let (html, page_scripts) =
        crate::page::load(&config.root, &config.entry, config.document.as_deref());
    crate::mark("page read");
    let font_ctx = crate::fonts::context();
    crate::mark("fonts (if RUSTX_FONTS)");
    let doc = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            base_url: Some(crate::net::ORIGIN.to_string()),
            net_provider: Some(std::sync::Arc::new(crate::net::Files {
                root: config.root.clone(),
            })),
            ua_stylesheets: vec![UserAgentStylesheet::default_sheet()],
            font_ctx,
            ..Default::default()
        },
    );
    crate::mark("document parsed");
    let mut native = NativeDoc::new(doc);
    // As the webview orders them: the application's scripts, then the page's.
    native.scripts = config.scripts.iter().cloned().chain(page_scripts).collect();
    native.root = config.root.clone();
    let ids = native.element_ids();

    crate::window::install();
    #[cfg(feature = "js")]
    crate::js::install();
    let event_loop = blitz_shell::create_default_event_loop();
    crate::mark("event loop (X11)");
    let (proxy, receiver) = BlitzShellProxy::new(event_loop.create_proxy());
    let waker = proxy.clone();
    rustx_webview::engine::set_waker(move || {
        WANTED.store(true, Ordering::Release);
        waker.wake_up();
    });
    ON_TICK.with(|t| *t.borrow_mut() = Some(hooks.on_tick));
    // The floor under work nothing announces, as the webview host has.
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(FLOOR.max(Duration::from_millis(16)));
            rustx_webview::host::wake();
        }
    });

    let mut app = BlitzApplication::new(proxy, receiver);
    let attributes = WindowAttributes::default()
        .with_title(config.title.clone())
        .with_surface_size(LogicalSize::new(config.size.0 as f64, config.size.1 as f64))
        .with_decorations(config.decorations)
        .with_window_icon(crate::window::icon(&config.root));
    app.add_window(WindowConfig::with_attributes(
        Box::new(native),
        LeanRenderer::new(),
        attributes,
    ));
    let shell = Shell {
        app,
        ready: Some(ids),
        trim_after_paint: false,
    };
    event_loop
        .run_app(Box::new(shell))
        .map_err(|e| HostError(format!("the native window could not run: {e}")))?;
    std::process::exit(0)
}

//! The window and its loop: winit through `blitz-shell`, with the rustx
//! frame run on the same thread, when the runtime asks for one.

use std::cell::RefCell;
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::render::LeanRenderer;
use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_shell::{BlitzApplication, BlitzShellProxy, WindowConfig};
use rustx_runtime::host::{Config, FLOOR, Hooks, HostError};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

use crate::apply::NativeDoc;

/// A frame was asked for (`rustx_runtime::host::wake`) and has not run.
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
            None => rustx_runtime::frame::tick(),
        })
    })
}

/// The same with the application's per-frame hook given (headless runs).
pub(crate) fn frame_with(doc: &mut NativeDoc, tick: &dyn Fn()) -> bool {
    let started = std::time::Instant::now();
    rustx_runtime::engine::frame_begun();
    // The pointer moves and wheel turns of the last frame, before the
    // runtime renders what they changed.
    crate::events::send(crate::events::take_bursts(doc));
    tick();
    let ticked = started.elapsed();
    let ops = rustx_runtime::engine::take_typed_ops();
    let count = ops.len();
    let mut changed = doc.apply_ops(&ops) > 0;
    // Sheets the application set from Rust (`rustx::style`).
    changed |= doc.apply_runtime_style();
    // `rustx::window::set_zoom`: Blitz lays the page out again at it.
    if let Some(zoom) = rustx_runtime::window::take_zoom() {
        blitz_dom::Document::inner_mut(doc).zoom_to(zoom);
        changed = true;
    }
    // Pictures decoded off this thread (`net::deliver`): taken in and drawn.
    if crate::net::take_landed() {
        blitz_dom::Document::inner_mut(doc).handle_messages();
        changed = true;
    }
    // Pictures a task published (`rustx::frame`): no command, a new image.
    changed |= crate::pictures::present(doc).pictures > 0;
    // A `<Viewport3D>` whose picture changed (`viewport3d::request_redraw`).
    #[cfg(feature = "viewport3d")]
    {
        changed |= crate::viewport3d::take_redraw();
    }
    let applied = started.elapsed();
    // What React was given, the window's events for it, its timers: their
    // writes are applied inside, so the document may have changed.
    let before = doc.applied;
    doc.run_js();
    changed |= doc.applied != before;
    if crate::render::frame_log() {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        eprintln!(
            "rustx-native tick: runtime {:.2} ms, {count} ops applied in {:.2} ms, JavaScript {:.2} ms, changed: {changed}",
            ms(ticked),
            ms(applied - ticked),
            ms(started.elapsed() - applied)
        );
    }
    if changed && let Some(title) = doc.new_title().filter(|t| !t.is_empty()) {
        rustx_runtime::window::set_title(&title);
    }
    changed
}

struct Shell {
    app: BlitzApplication<LeanRenderer>,
    /// The page's element ids, sent once the window exists.
    ready: Option<Vec<String>>,
    /// Hand freed start-up memory back at the next quiet wake.
    trim_after_paint: bool,
    /// Per window: when it was last painted, and whether a paint asked for
    /// sooner than one frame after it waits (`FRAME`).
    paced: HashMap<WindowId, (Instant, bool)>,
    /// Where and how big the window opens, applied once it exists.
    placement: Option<Placement>,
    /// The application's name, for the saved window state.
    title: String,
    /// The user moved or resized the window; saved once they stop.
    unsaved: Option<Instant>,
    remember: bool,
    /// A person or the page asked for the next frame: never slowed down.
    urgent: bool,
    /// Paints that the pacing lets through at once: a person's input
    /// gives two (the one Blitz asks for, and the one showing what its
    /// handlers wrote), so a click is never held behind an animation.
    unpaced: u8,
    /// The pointer is on a frameless window's edge: the cursor shows the resize arrows.
    on_edge: bool,
}

/// Where the size and position the user left are kept (as the webview host).
const STATE_FILE: &str = "window-state.json";

/// How the window opens: the facade's `Config` (`min_size`, `centered`,
/// `position`, `remember_window`...), said before the loop starts.
struct Placement {
    plan: rustx_runtime::window::Plan,
    /// Logical pixels.
    size: (u32, u32),
    /// What the user left last time: x, y, width, height, maximized.
    saved: Option<(i32, i32, u32, u32, bool)>,
}

fn remembered(title: &str) -> Option<(i32, i32, u32, u32, bool)> {
    let text = rustx_os::data::read_text(title, STATE_FILE).ok()??;
    let saved: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some((
        saved["x"].as_i64()? as i32,
        saved["y"].as_i64()? as i32,
        (saved["w"].as_u64()? as u32).max(200),
        (saved["h"].as_u64()? as u32).max(150),
        saved["maximized"].as_bool().unwrap_or(false),
    ))
}

fn remember_now(title: &str, window: &dyn Window) {
    if window.is_minimized() == Some(true) || window.fullscreen().is_some() {
        return;
    }
    let k = window.scale_factor();
    let Ok(at) = window.outer_position() else {
        return;
    };
    let size = window.surface_size();
    let saved = serde_json::json!({
        "x": (at.x as f64 / k).round() as i64, "y": (at.y as f64 / k).round() as i64,
        "w": (size.width as f64 / k).round() as u64, "h": (size.height as f64 / k).round() as u64,
        "maximized": window.is_maximized(),
    });
    let _ = rustx_os::data::write_text(title, STATE_FILE, &saved.to_string());
}

/// A native Wayland window: its connection and surface, for
/// `rustx::os::drag::start` to drag out of it.
#[cfg(target_os = "linux")]
fn attach_wayland(window: &dyn Window) {
    use winit::raw_window_handle::{
        HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
    };
    let (Ok(display), Ok(surface)) = (window.display_handle(), window.window_handle()) else {
        return;
    };
    if let (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(w)) =
        (display.as_raw(), surface.as_raw())
    {
        // SAFETY: winit's connection and the window's surface, which live as
        // long as the window, the application's.
        let attached =
            unsafe { rustx_os::drag::attach_wayland(d.display.as_ptr(), w.surface.as_ptr()) };
        if let Err(e) = attached {
            eprintln!("rustx: dragging out of the window: {e}");
        }
    }
}

/// The window as `rustx_os` names it.
pub(crate) fn pane_of(window: &dyn Window) -> Option<rustx_os::window::Pane> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let pane = match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => h.window as isize,
        RawWindowHandle::Xcb(h) => h.window.get() as isize,
        RawWindowHandle::Win32(h) => h.hwnd.get(),
        RawWindowHandle::AppKit(h) => h.ns_view.as_ptr() as isize,
        _ => return None,
    };
    Some(rustx_os::window::Pane(pane))
}

/// Frost what is behind the window. X11 and Windows through `rustx_os`
/// (KWin's property, Acrylic); Wayland (`ext-background-effect-v1`,
/// `org_kde_kwin_blur`) and macOS (`NSVisualEffectView`) through winit,
/// whose window already knows its surface and its content view.
///
/// `Config::glass` on macOS asks for the system's own glass
/// (`NSGlassEffectView`, macOS 26), which `rustx_os` falls back from to
/// the frost on an older one.
fn blur(window: &dyn Window, plan: &rustx_runtime::window::Plan) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let raw = window.window_handle().map(|h| h.as_raw());
    if plan.glass
        && matches!(raw, Ok(RawWindowHandle::AppKit(_)))
        && let Some(pane) = pane_of(window)
    {
        if let Err(e) = rustx_os::window::glass_behind(pane, f64::from(plan.corner_radius)) {
            eprintln!("rustx: glass behind the window: {e}");
        }
        return;
    }
    let through_winit = matches!(
        raw,
        Ok(RawWindowHandle::Wayland(_) | RawWindowHandle::AppKit(_))
    );
    match through_winit {
        true => window.set_blur(true),
        false => {
            if let Some(pane) = pane_of(window) {
                let _ = rustx_os::window::blur_behind(pane);
            }
        }
    }
}

/// The window when it first shows, for `rustx::window::state()`: its place,
/// size and scale, none of the `is_*` questions.
fn publish_state(window: &dyn Window) {
    let at = window.outer_position().unwrap_or_default();
    let size = window.surface_size();
    let outer = window.outer_size();
    rustx_runtime::window::publish(rustx_runtime::window::State {
        x: at.x,
        y: at.y,
        width: size.width,
        height: size.height,
        outer_width: outer.width,
        outer_height: outer.height,
        scale: window.scale_factor(),
        focused: true,
        visible: true,
        ..Default::default()
    });
}

/// `state()` after a window event, from what the event says: asking the
/// window itself from inside its event froze the macOS installer (CI,
/// it ships, 2026-12-31), so nothing is asked here.
fn publish_event(said: &rustx_runtime::window::Event) {
    use rustx_runtime::window::Event;
    let mut now = rustx_runtime::window::state();
    match *said {
        Event::Moved { x, y } => (now.x, now.y) = (x, y),
        Event::Resized { width, height } => {
            // The frame keeps its thickness.
            now.outer_width = (now.outer_width + width).saturating_sub(now.width);
            now.outer_height = (now.outer_height + height).saturating_sub(now.height);
            (now.width, now.height) = (width, height);
        }
        Event::Focused(on) => now.focused = on,
        Event::CloseRequested => {}
    }
    rustx_runtime::window::publish(now);
}

/// Put the new window where it was asked to be, never larger than its
/// screen: a size that does not fit is shrunk and the window centred, as a
/// person would do. Then show it.
fn place(window: &dyn Window, p: &Placement) {
    let k = window.scale_factor();
    crate::damage::set_scale(k);
    let screen = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
        .and_then(|m| {
            let at = m.position().unwrap_or_default();
            let mode = m.current_video_mode()?;
            if let Some(rate) = mode.refresh_rate_millihertz() {
                SCREEN_FRAME.store(frame_for(rate.get()).as_micros() as u64, Ordering::Relaxed);
            }
            let size = mode.size();
            Some((
                at.x as f64 / k,
                at.y as f64 / k,
                size.width as f64 / k,
                size.height as f64 / k,
            ))
        });
    let (mut w, mut h) = match p.saved {
        Some((_, _, w, h, _)) => (w as f64, h as f64),
        None => (p.size.0 as f64, p.size.1 as f64),
    };
    let mut shrunk = false;
    if let Some((_, _, sw, sh)) = screen {
        // Room for a panel and the window's frame.
        let (fw, fh) = (sw.min(w), (sh - 40.0).max(sh * 0.8).min(h));
        if fw < w || fh < h {
            shrunk = true;
            (w, h) = (fw, fh);
            let _ = window.request_surface_size(LogicalSize::new(w, h).into());
        }
    }
    let at = match (p.saved, p.plan.position) {
        (Some((x, y, ..)), _) if !shrunk => Some((x as f64, y as f64)),
        (None, Some((x, y))) if !shrunk => Some((x as f64, y as f64)),
        _ if p.plan.centered || shrunk || p.saved.is_some() => screen.map(|(sx, sy, sw, sh)| {
            (
                sx + ((sw - w) / 2.0).max(0.0),
                sy + ((sh - h) / 2.0).max(0.0),
            )
        }),
        _ => None,
    };
    if let Some((x, y)) = at {
        window.set_outer_position(LogicalPosition::new(x, y).into());
    }
    if matches!(p.saved, Some((.., true))) {
        window.set_maximized(true);
    }
    window.set_visible(true);
    publish_state(window);
}

/// The shortest time between two paints of one window, when the screen's
/// rate is not known: 60 a second. An animation asks for a redraw after
/// every paint; without this, it would paint (and run a script frame) as
/// fast as the processor allows.
const FRAME: Duration = Duration::from_micros(16_600);

/// The screen's own frame, in microseconds, set when the window opens: a
/// 120 or 144 Hz screen gets as many paints (a camera, an animation).
static SCREEN_FRAME: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(FRAME.as_micros() as u64);

/// The gap between paints on a screen refreshed `millihertz` times a
/// thousand seconds: a little under its period, as `FRAME` is under 60's,
/// so a paint is never a refresh late. From 30 to 240 Hz.
fn frame_for(millihertz: u32) -> Duration {
    let period = 1_000_000_000.0 / millihertz.max(1) as f64;
    Duration::from_micros((period * 0.996).clamp(4_150.0, 33_200.0) as u64)
}

/// The gap between two paints of an animation that has changed no pixel
/// for `STILL_AFTER` frames: one on an element nobody sees (clipped, under
/// another, transparent). Browsers stop ticking those; this paints it four
/// times a second, enough to notice when it shows again.
const STILL_GAP: Duration = Duration::from_millis(250);
const STILL_AFTER: u32 = 6;

/// Whether a redraw asked for at `now` waits: the window was last painted
/// at `last`, and paints are at least `gap` apart, unless it shows a
/// person's input.
fn hold(now: Instant, last: Instant, gap: Duration, input: bool) -> bool {
    !input && now < last + gap
}

impl Shell {
    /// The shortest time before the next paint: a frame, or `STILL_GAP` for
    /// an animation that shows nothing, unless a person or the page asked.
    fn gap(&self) -> Duration {
        let still = crate::render::STILL_FRAMES.load(Ordering::Relaxed);
        if !self.urgent && still >= STILL_AFTER {
            STILL_GAP
        } else {
            Duration::from_micros(SCREEN_FRAME.load(Ordering::Relaxed))
        }
    }

    fn run_frame(&mut self) {
        guarded("a frame", || self.frame_unguarded());
    }

    fn frame_unguarded(&mut self) {
        let mut close = false;
        for view in self.app.windows.values_mut() {
            let asked = crate::window::drain(view.window.as_ref());
            close |= asked.close;
            if asked.print {
                crate::print::page(view.doc.as_mut());
            }
        }
        if close {
            // `window::shut()`: the place is kept as when the × closes it.
            if self.remember
                && let Some(view) = self.app.windows.values().next()
            {
                remember_now(&self.title, view.window.as_ref());
            }
            rustx_runtime::engine::shut_down();
            std::process::exit(0);
        }
        for view in self.app.windows.values_mut() {
            let doc = view.downcast_doc_mut::<NativeDoc>();
            if frame(doc) {
                self.urgent = true;
                view.request_redraw();
            }
        }
        crate::latency::frame_ran();
    }
}

impl ApplicationHandler for Shell {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.app.can_create_surfaces(event_loop);
        // Blitz takes the window system's theme, and light when it gives
        // none (X11 often does): the desktop's own setting then, so the CSS
        // and the page's `matchMedia` agree from the first frame.
        for view in self.app.windows.values_mut() {
            if view.window.theme().is_none() || std::env::var_os("RUSTX_THEME").is_some() {
                let dark = desktop_prefers_dark();
                let doc = view.downcast_doc_mut::<NativeDoc>();
                blitz_dom::Document::inner_mut(doc)
                    .viewport_mut()
                    .color_scheme = if dark {
                    blitz_traits::shell::ColorScheme::Dark
                } else {
                    blitz_traits::shell::ColorScheme::Light
                };
            }
        }
        // Which window `rustx::os::drag::start` drags out of: `None` is a
        // native Wayland window, which it cannot reach and says so.
        if let Some(view) = self.app.windows.values().next() {
            rustx_os::drag::attach(pane_of(view.window.as_ref()));
            #[cfg(target_os = "linux")]
            attach_wayland(view.window.as_ref());
        }
        if let Some(p) = self.placement.take() {
            for view in self.app.windows.values() {
                place(view.window.as_ref(), &p);
                if p.plan.blur {
                    blur(view.window.as_ref(), &p.plan);
                }
            }
        }
        if let Some(ids) = self.ready.take() {
            // What the interpreter's `ready` says: mount, then draw at once.
            crate::mark("window + renderer");
            rustx_runtime::engine::ready(ids);
            crate::mark("page mounted");
            WANTED.store(false, Ordering::Release);
            self.run_frame();
            crate::mark("first frame applied");
            // After the first paint has run (it is on its way), not before.
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(2));
                rustx_runtime::host::wake();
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
        if matches!(event, WindowEvent::RedrawRequested) {
            let now = Instant::now();
            let gap = self.gap();
            let slot = self.paced.entry(window_id).or_insert((now - gap, false));
            let input = self.unpaced > 0;
            if hold(now, slot.0, gap, input) {
                crate::latency::held();
                slot.1 = true;
                return;
            }
            *slot = (now, false);
            self.urgent = false;
            self.unpaced = self.unpaced.saturating_sub(1);
        } else {
            // Input, a resize, focus: the next frame is for a person.
            self.urgent = true;
            // A button acts on its release, a key on its press.
            let kind = match &event {
                WindowEvent::PointerButton { state, .. } => {
                    Some(if state.is_pressed() { "press" } else { "click" })
                }
                WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => Some("key"),
                WindowEvent::MouseWheel { .. } => Some("wheel"),
                _ => None,
            };
            if let Some(kind) = kind {
                crate::latency::input(kind);
                self.unpaced = 2;
            }
        }
        // What `rustx::window::state()` answers and `on_event` hears: the
        // native window never said it, so both stayed at nothing.
        let said = match &event {
            WindowEvent::Moved(at) => {
                Some(rustx_runtime::window::Event::Moved { x: at.x, y: at.y })
            }
            WindowEvent::SurfaceResized(size) => Some(rustx_runtime::window::Event::Resized {
                width: size.width,
                height: size.height,
            }),
            WindowEvent::Focused(on) => Some(rustx_runtime::window::Event::Focused(*on)),
            _ => None,
        };
        if let Some(said) = said {
            publish_event(&said);
            rustx_runtime::window::told(said);
        }
        if self.remember
            && matches!(
                event,
                WindowEvent::SurfaceResized(_) | WindowEvent::Moved(_)
            )
        {
            self.unsaved = Some(Instant::now());
        }
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = &event {
            crate::damage::set_scale(*scale_factor);
        }
        // F12: the Chrome DevTools on this window's page (the `devtools`
        // feature; a debug tool, so not in a build without it).
        #[cfg(feature = "devtools")]
        if let WindowEvent::KeyboardInput { event: key, .. } = &event
            && key.state.is_pressed()
            && !key.repeat
            && key.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::F12)
            && let Some(view) = self.app.windows.get(&window_id)
        {
            let doc_id = view.doc.inner().id();
            self.app.open_devtools(doc_id);
            return;
        }
        let close = matches!(event, WindowEvent::CloseRequested);
        if close
            && self.remember
            && let Some(view) = self.app.windows.get(&window_id)
        {
            remember_now(&self.title, view.window.as_ref());
        }
        if close {
            if !rustx_runtime::engine::close_requested() {
                return;
            }
            rustx_runtime::engine::shut_down();
        }
        // Shown again (focused, uncovered): the window system kept none of its
        // pixels, so the next frame goes out whole, not only what changed.
        if matches!(
            event,
            WindowEvent::Focused(true) | WindowEvent::Occluded(false)
        ) {
            crate::render::WHOLE.store(true, Ordering::Release);
            if let Some(view) = self.app.windows.get(&window_id) {
                view.window.request_redraw();
            }
        }
        // A frameless window has no frame to pull: its outer few pixels do it.
        let pointer = match &event {
            WindowEvent::PointerMoved { position, .. } => Some((*position, false)),
            WindowEvent::PointerButton {
                state,
                position,
                button,
                ..
            } if state.is_pressed()
                && button.clone().mouse_button() == Some(winit::event::MouseButton::Left) =>
            {
                Some((*position, true))
            }
            _ => None,
        };
        if let Some((at, pressed)) = pointer
            && let Some(view) = self.app.windows.get(&window_id)
        {
            let w = view.window.as_ref();
            let side = if w.is_decorated() || w.is_maximized() || !w.is_resizable() {
                None
            } else {
                let size = w.surface_size();
                edge(
                    at.x,
                    at.y,
                    size.width as f64,
                    size.height as f64,
                    6.0 * w.scale_factor(),
                )
            };
            if pressed && let Some(side) = side {
                let _ = w.drag_resize_window(side);
                return;
            }
            if side.is_some() || self.on_edge {
                guarded("a window event", || {
                    self.app.window_event(event_loop, window_id, event)
                });
                if let Some(view) = self.app.windows.get(&window_id) {
                    let icon = side
                        .map(winit::cursor::CursorIcon::from)
                        .unwrap_or_default();
                    view.window.set_cursor(icon.into());
                }
                self.on_edge = side.is_some();
                return;
            }
        }
        // Painting happens here (`RedrawRequested`), and so do Blitz's
        // event handling and the page's handlers.
        guarded("a window event", || {
            self.app.window_event(event_loop, window_id, event)
        });
        // What handlers wrote is applied once the events waiting now are
        // all handled (`about_to_wait`): one frame for a burst of them.
        if close && WANTED.swap(false, Ordering::AcqRel) {
            self.run_frame();
        }
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        if WANTED.swap(false, Ordering::AcqRel) {
            self.run_frame();
        }
        self.app.about_to_wait(event_loop);
        // What the user left, once they have stopped moving it.
        if self
            .unsaved
            .is_some_and(|at| at.elapsed() > Duration::from_millis(500))
        {
            self.unsaved = None;
            for view in self.app.windows.values() {
                remember_now(&self.title, view.window.as_ref());
            }
        }
        // Paints held back by `FRAME`: asked for once it has passed.
        let now = Instant::now();
        let gap = self.gap();
        let mut next: Option<Instant> = None;
        for (id, (last, pending)) in self.paced.iter_mut() {
            if !*pending {
                continue;
            }
            let due = *last + gap;
            if due <= now {
                *pending = false;
                if let Some(view) = self.app.windows.get(id) {
                    view.window.request_redraw();
                }
            } else {
                next = Some(next.map_or(due, |n| n.min(due)));
            }
        }
        if let Some(due) = next {
            match event_loop.control_flow() {
                ControlFlow::Poll => {}
                ControlFlow::WaitUntil(t) => {
                    event_loop.set_control_flow(ControlFlow::WaitUntil(t.min(due)))
                }
                _ => event_loop.set_control_flow(ControlFlow::WaitUntil(due)),
            }
        }
    }
}

/// One malloc arena and memory handed back early: the window's whole life
/// is on one thread, and a few MB is the budget.
fn lean_malloc() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 1);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
    }
}

/// Give back what start-up freed (parsing, the first style and layout).
fn trim() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Restyles on Stylo's thread pool when the machine has more than two
/// cores (`RUSTX_STYLE_THREADS=0` keeps them on the window's thread):
/// Stylo goes parallel only for restyles large enough to pay for it, and a
/// theme switch over 9,000 elements styles 1.6 times faster on 4 cores.
fn style_threading() -> blitz_dom::StyleThreading {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let off = std::env::var("RUSTX_STYLE_THREADS").is_ok_and(|v| v == "0");
    if cores > 2 && !off {
        blitz_dom::StyleThreading::Parallel
    } else {
        blitz_dom::StyleThreading::Sequential
    }
}

pub(crate) fn run(config: Config, hooks: Hooks) -> Result<Infallible, HostError> {
    lean_malloc();
    crate::net::decode_off_thread();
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
            ua_stylesheets: crate::ua::sheets(),
            style_threading: style_threading(),
            font_ctx,
            ..Default::default()
        },
    );
    crate::mark("document parsed");
    let mut native = NativeDoc::new(doc);
    // As the webview orders them: the application's scripts, then the page's.
    native.page_has_scripts = !page_scripts.is_empty()
        // A `contenteditable` in `index.html` is edited by the engine too.
        || blitz_dom::Document::inner(&native.html).query_selector("[contenteditable]").ok().flatten().is_some();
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
    rustx_runtime::engine::set_waker(move || {
        WANTED.store(true, Ordering::Release);
        waker.wake_up();
    });
    ON_TICK.with(|t| *t.borrow_mut() = Some(hooks.on_tick));
    // The floor under work nothing announces, as the webview host has.
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(FLOOR.max(Duration::from_millis(16)));
            rustx_runtime::host::wake();
        }
    });

    let mut app = BlitzApplication::new(proxy, receiver);
    let plan = rustx_runtime::window::planned();
    #[cfg(feature = "js")]
    crate::js::set_app(&config.title);
    let saved = if plan.remember {
        remembered(&config.title)
    } else {
        None
    };
    let (w, h) = saved.map_or(config.size, |s| (s.2, s.3));
    // Built hidden, shown once placed (`place`): no jump on the screen.
    let mut attributes = WindowAttributes::default()
        .with_title(config.title.clone())
        .with_surface_size(LogicalSize::new(w as f64, h as f64))
        .with_decorations(config.decorations)
        .with_resizable(plan.resizable)
        .with_visible(false)
        .with_transparent(plan.transparent)
        .with_window_icon(crate::window::icon(&config.root));
    if let Some((w, h)) = plan.min_size {
        attributes = attributes.with_min_surface_size(LogicalSize::new(w as f64, h as f64));
    }
    if let Some((w, h)) = plan.max_size {
        attributes = attributes.with_max_surface_size(LogicalSize::new(w as f64, h as f64));
    }
    if plan.always_on_top {
        attributes = attributes.with_window_level(WindowLevel::AlwaysOnTop);
    }
    let remember = plan.remember;
    let zoom = plan.zoom;
    crate::damage::see_through(plan.transparent, surface_of(&plan));
    // The alpha byte reaches the compositor on macOS and Wayland too
    // (vendor/softbuffer: X11 and Windows already carry it).
    softbuffer::present_alpha(plan.transparent);
    let placement = Some(Placement {
        plan,
        size: (w, h),
        saved,
    });
    app.add_window(
        WindowConfig::with_attributes(Box::new(native), LeanRenderer::new(), attributes)
            .with_zoom(zoom),
    );
    let shell = Shell {
        app,
        ready: Some(ids),
        trim_after_paint: false,
        paced: HashMap::new(),
        placement,
        title: config.title.clone(),
        unsaved: None,
        remember,
        urgent: true,
        unpaced: 0,
        on_edge: false,
    };
    event_loop
        .run_app(Box::new(shell))
        .map_err(|e| HostError(format!("the native window could not run: {e}")))?;
    std::process::exit(0)
}

/// Which edge or corner of a `width` × `height` surface the point is on,
/// within `band` pixels of it (corners take twice that along each side).
fn edge(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    band: f64,
) -> Option<winit::window::ResizeDirection> {
    use winit::window::ResizeDirection as D;
    let corner = band * 2.0;
    let (left, right) = (x < band, x > width - band);
    let (top, bottom) = (y < band, y > height - band);
    let (near_left, near_right) = (x < corner, x > width - corner);
    let (near_top, near_bottom) = (y < corner, y > height - corner);
    Some(match () {
        _ if (top && near_left) || (left && near_top) => D::NorthWest,
        _ if (top && near_right) || (right && near_top) => D::NorthEast,
        _ if (bottom && near_left) || (left && near_bottom) => D::SouthWest,
        _ if (bottom && near_right) || (right && near_bottom) => D::SouthEast,
        _ if top => D::North,
        _ if bottom => D::South,
        _ if left => D::West,
        _ if right => D::East,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_edges_of_a_frameless_window_resize_it() {
        use winit::window::ResizeDirection as D;
        let at = |x, y| super::edge(x, y, 800.0, 600.0, 6.0);
        assert_eq!(at(400.0, 300.0), None);
        assert_eq!(at(2.0, 300.0), Some(D::West));
        assert_eq!(at(798.0, 300.0), Some(D::East));
        assert_eq!(at(400.0, 1.0), Some(D::North));
        assert_eq!(at(400.0, 597.0), Some(D::South));
        assert_eq!(at(3.0, 10.0), Some(D::NorthWest));
        assert_eq!(at(795.0, 598.0), Some(D::SouthEast));
    }

    use super::*;

    #[test]
    fn a_redraw_sooner_than_a_frame_after_a_paint_waits() {
        let last = Instant::now();
        assert!(hold(last + Duration::from_millis(5), last, FRAME, false));
        assert!(!hold(last + FRAME, last, FRAME, false));
    }

    #[test]
    fn an_animation_nobody_sees_waits_a_quarter_second() {
        let last = Instant::now();
        assert!(hold(
            last + Duration::from_millis(100),
            last,
            STILL_GAP,
            false
        ));
        assert!(!hold(last + STILL_GAP, last, STILL_GAP, false));
    }

    #[test]
    fn a_paint_that_shows_input_never_waits() {
        let last = Instant::now();
        assert!(!hold(last + Duration::from_millis(1), last, FRAME, true));
        assert!(!hold(
            last + Duration::from_millis(1),
            last,
            STILL_GAP,
            true
        ));
    }

    #[test]
    fn the_gap_between_paints_follows_the_screen() {
        assert_eq!(frame_for(60_000), FRAME);
        assert_eq!(frame_for(59_940).as_micros(), 16_616);
        assert_eq!(frame_for(144_000).as_micros(), 6_916);
        // Out of range: 240 at most, 30 at least.
        assert_eq!(frame_for(500_000).as_micros(), 4_150);
        assert_eq!(frame_for(1_000).as_micros(), 33_200);
    }
}

/// What the engine paints of the window itself, from the plan.
pub(crate) fn surface_of(plan: &rustx_runtime::window::Plan) -> crate::damage::Surface {
    crate::damage::Surface {
        tint: plan.tint,
        radius: f64::from(plan.corner_radius),
        glass: plan.glass,
    }
}

/// Panics in a row, in the loop's own steps.
static PANICS_IN_A_ROW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Run one step of the loop. A panic in it (Blitz, a host function, the
/// page's handlers) used to unwind through winit and end the process
/// without `shut_down`: no component `Drop`, nothing saved. Now it is
/// reported and the loop goes on; three in a row mean the document is
/// probably broken, and the program ends cleanly.
fn guarded(what: &str, step: impl FnOnce()) {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(step));
    if give_up_after(outcome.is_err(), &PANICS_IN_A_ROW) {
        eprintln!("rustx: {what} panicked three times in a row; closing the application");
        rustx_runtime::engine::shut_down();
        std::process::exit(1);
    } else if outcome.is_err() {
        eprintln!("rustx: {what} panicked (see above); the window goes on");
    }
}

/// Count a step's outcome; whether this is the third failure in a row.
fn give_up_after(failed: bool, in_a_row: &std::sync::atomic::AtomicU32) -> bool {
    if !failed {
        in_a_row.store(0, Ordering::Relaxed);
        return false;
    }
    in_a_row.fetch_add(1, Ordering::Relaxed) + 1 >= 3
}

#[cfg(test)]
mod guard_tests {
    use super::give_up_after;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn three_panics_in_a_row_give_up_and_a_good_step_resets_the_count() {
        let n = AtomicU32::new(0);
        assert!(!give_up_after(true, &n));
        assert!(!give_up_after(true, &n));
        assert!(!give_up_after(false, &n), "a good step in between");
        assert!(!give_up_after(true, &n));
        assert!(!give_up_after(true, &n));
        assert!(give_up_after(true, &n), "the third in a row");
    }
}

/// Whether the desktop asks for dark: `RUSTX_THEME=dark|light` first, then
/// the portal's `color-scheme` (gsettings), then a GTK theme named `...dark`.
pub(crate) fn desktop_prefers_dark() -> bool {
    static DARK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DARK.get_or_init(|| {
        if let Ok(theme) = std::env::var("RUSTX_THEME") {
            return theme.eq_ignore_ascii_case("dark");
        }
        #[cfg(target_os = "linux")]
        {
            let read = |key: &str| {
                std::process::Command::new("gsettings")
                    .args(["get", "org.gnome.desktop.interface", key])
                    .output()
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase())
                    .unwrap_or_default()
            };
            let scheme = read("color-scheme");
            if scheme.contains("dark") {
                return true;
            }
            if scheme.contains("light") {
                return false;
            }
            if let Ok(theme) = std::env::var("GTK_THEME") {
                return theme.to_lowercase().contains("dark");
            }
            return read("gtk-theme").contains("dark");
        }
        #[allow(unreachable_code)]
        false
    })
}

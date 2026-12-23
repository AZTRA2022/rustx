//! rustx's own native engine: the runtime's commands applied to an element
//! tree of its own (`tree`), styled from inline declarations (`style`), laid
//! out by Taffy and Parley and drawn by Vello on the CPU (`view`), in a
//! winit window through softbuffer. No Blitz, no Stylo, no JavaScript.
//!
//! shortcut: a prototype (phase 3, task 1 of the pure-Rust plan): inline
//! styles only, no style sheets, focus, keyboard, text fields, scrolling or
//! accessibility yet. Measured against the Blitz engine before going further.

pub mod style;
pub mod tree;
pub mod view;
mod window;

use std::convert::Infallible;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use rustx_webview::host::{Config, Hooks, HostError};
use serde_json::json;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ButtonSource, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::tree::Tree;
use crate::view::View;

/// Make `App::run` start this engine unless `RUSTX_ENGINE=webview`.
pub fn install() {
    rustx_webview::engine::set_runner(run);
}

/// The ids of the page's elements (`<div id="app">`), where pages mount.
pub fn page_ids(html: &str) -> Vec<String> {
    let body = html.find("<body").map_or(html, |at| &html[at..]);
    let mut ids = Vec::new();
    let mut rest = body;
    while let Some(at) = rest.find(" id=\"") {
        rest = &rest[at + 5..];
        if let Some(end) = rest.find('"') {
            ids.push(rest[..end].to_string());
        }
    }
    ids
}

/// The page laid out and painted into RGBA bytes, as a window would show it.
/// The page laid out in CSS pixels and painted at `scale` device pixels each.
pub fn render(tree: &Tree, view: &mut View, renderer: &mut VelloCpuImageRenderer, physical: (u32, u32), scale: f64, out: &mut Vec<u8>) {
    view.layout(tree, ((physical.0 as f64 / scale) as f32, (physical.1 as f64 / scale) as f32));
    out.resize((physical.0 * physical.1 * 4) as usize, 0);
    renderer.resize(physical.0, physical.1);
    renderer.reset();
    renderer.render(|scene| view.paint(tree, scene, peniko::Color::WHITE, kurbo::Affine::scale(scale)), out);
}

struct Engine {
    tree: Tree,
    view: View,
    tick: Box<dyn Fn()>,
    ids: Option<Vec<String>>,
    config: Config,
    window: Option<Arc<dyn Window>>,
    surface: Option<softbuffer::Surface<Arc<dyn Window>, Arc<dyn Window>>>,
    renderer: VelloCpuImageRenderer,
    pixels: Vec<u8>,
    pointer: (f64, f64),
    pressed_on: Option<tree::Id>,
    early: u32,
}

impl Engine {
    /// One rustx frame: the runtime runs, its commands are applied.
    fn frame(&mut self) -> bool {
        rustx_webview::engine::frame_begun();
        (self.tick)();
        let ops = rustx_webview::engine::take_ops();
        let changed = self.tree.apply(&ops) > 0;
        if std::env::var_os("RUSTX_VIEW_DEBUG").is_some() && !ops.is_empty() {
            eprintln!("rustx-view: {} ops, changed {changed}", ops.len());
        }
        if changed && let Some(t) = self.tree.title.take() {
            rustx_webview::window::set_title(&t);
        }
        changed
    }

    fn send(&self, node: tree::Id, name: &str) {
        let Some((target, runtime)) = self.tree.listener(node, name) else { return };
        let _ = target;
        let record = json!({
            "kind": name, "x": self.pointer.0, "y": self.pointer.1,
            "button": 0, "value": "", "key": "", "checked": false,
            "shift": false, "control": false, "alt": false, "meta": false,
        });
        if let Ok(value) = rustx_webview::protocol::json_to_value(&record, 0) {
            rustx_webview::engine::event(runtime, name, &value, 0);
        }
    }

    fn paint(&mut self) {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else { return };
        let size = window.surface_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let scale = window.scale_factor();
        let _ = surface.resize(NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap());
        let started = std::time::Instant::now();
        render(&self.tree, &mut self.view, &mut self.renderer, (w, h), scale, &mut self.pixels);
        if std::env::var_os("RUSTX_FRAME_LOG").is_some() {
            eprintln!("rustx-view frame: {:.2} ms, {} boxes, {}x{}", started.elapsed().as_secs_f64() * 1000.0, self.view.placed.len(), w, h);
        }
        let Ok(mut buffer) = surface.buffer_mut() else { return };
        for (px, rgba) in buffer.iter_mut().zip(self.pixels.chunks_exact(4)) {
            *px = (rgba[0] as u32) << 16 | (rgba[1] as u32) << 8 | rgba[2] as u32;
        }
        let _ = buffer.present();
        // `RUSTX_VIEW_SHOT=frame.ppm`: what was painted, as an image file.
        if let Some(path) = std::env::var_os("RUSTX_VIEW_SHOT") {
            let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
            for p in self.pixels.chunks_exact(4) {
                ppm.extend_from_slice(&p[..3]);
            }
            let _ = std::fs::write(path, ppm);
        }
    }
}

impl ApplicationHandler for Engine {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = WindowAttributes::default()
            .with_title(self.config.title.clone())
            .with_surface_size(LogicalSize::new(self.config.size.0 as f64, self.config.size.1 as f64))
            .with_decorations(self.config.decorations);
        let window: Arc<dyn Window> = Arc::from(event_loop.create_window(attributes).expect("a window"));
        let context = softbuffer::Context::new(window.clone()).expect("a display");
        self.surface = Some(softbuffer::Surface::new(&context, window.clone()).expect("a surface"));
        self.window = Some(window);
        if let Some(ids) = self.ids.take() {
            rustx_webview::engine::ready(ids);
        }
        self.frame();
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &dyn ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if rustx_webview::engine::close_requested() {
                    rustx_webview::engine::shut_down();
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => self.paint(),
            // X11 without a compositor keeps no copy of the window: shown,
            // uncovered or focused again, it is painted again.
            WindowEvent::SurfaceResized(_) | WindowEvent::Focused(_) | WindowEvent::Occluded(false) => {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::PointerMoved { position, .. } => {
                let scale = self.window.as_ref().map_or(1.0, |w| w.scale_factor());
                self.pointer = (position.x / scale, position.y / scale);
            }
            WindowEvent::PointerButton { state, button: ButtonSource::Mouse(MouseButton::Left), .. } => {
                let hit = self.view.hit(&self.tree, self.pointer.0, self.pointer.1);
                match state {
                    ElementState::Pressed => {
                        self.pressed_on = hit;
                        if let Some(n) = hit {
                            self.send(n, "mousedown");
                        }
                    }
                    ElementState::Released => {
                        if let Some(n) = hit {
                            self.send(n, "mouseup");
                            if self.pressed_on.is_some() {
                                self.send(n, "click");
                            }
                        }
                        self.pressed_on = None;
                    }
                }
                rustx_webview::host::wake();
            }
            _ => {}
        }
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        if let Some(w) = &self.window
            && window::drain(w.as_ref())
        {
            rustx_webview::engine::shut_down();
            event_loop.exit();
            return;
        }
        let changed = self.frame();
        // The first frames after the window opens: it may not be on screen yet.
        self.early = self.early.saturating_sub(1);
        if (changed || self.early > 0)
            && let Some(w) = &self.window
        {
            w.request_redraw();
        }
    }
}

fn run(config: Config, hooks: Hooks) -> Result<Infallible, HostError> {
    let html = match &config.document {
        Some(d) => d.clone(),
        None => std::fs::read_to_string(config.root.join(config.entry.trim_start_matches('/')))
            .unwrap_or_else(|_| "<body><div id=\"app\"></div></body>".to_string()),
    };
    let ids = page_ids(&html);
    window::install();
    let event_loop = EventLoop::new().map_err(|e| HostError(format!("no event loop: {e}")))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    rustx_webview::engine::set_waker(move || proxy.wake_up());
    // The floor under work nothing announces (timers, tasks), as the other engines have.
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_millis(16));
            rustx_webview::host::wake();
        }
    });
    let engine = Engine {
        tree: Tree::new(&ids),
        view: View::new(),
        tick: hooks.on_tick,
        ids: Some(ids),
        config,
        window: None,
        surface: None,
        renderer: VelloCpuImageRenderer::new(1, 1),
        pixels: Vec::new(),
        pointer: (0.0, 0.0),
        pressed_on: None,
        early: 20,
    };
    event_loop
        .run_app(Box::new(engine))
        .map_err(|e| HostError(format!("the window could not run: {e}")))?;
    std::process::exit(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_names_where_pages_mount() {
        assert_eq!(page_ids("<head><meta id=\"x\"></head><body><div id=\"app\"></div></body>"), ["app"]);
    }
}

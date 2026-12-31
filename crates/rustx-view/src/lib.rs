//! rustx's own native engine: the runtime's commands applied to an element
//! tree of its own (`tree`), styled from style sheets and inline
//! declarations (`css`, `style`), laid out by Taffy and Parley and drawn by
//! Vello on the CPU (`view`), in a winit window through softbuffer. No
//! Blitz, no Stylo, no JavaScript.
//!
//! Events: pointer (move, down, up, click, double click, context menu,
//! enter, leave), wheel and scrolling, keyboard with focus and Tab, typing
//! in fields with a caret, selection, the clipboard and IME, check boxes,
//! labels, forms. A frame lays out again only
//! when the tree or what the style sheets react to changed, and draws only
//! when something did.

#[cfg(feature = "a11y")]
mod a11y;
pub mod css;
#[allow(dead_code)] // The copy keeps what rustx-native reads (frame log, shares).
mod damage;
#[cfg(feature = "gpu")]
mod gpu;
pub mod headless;
mod placement;
mod rich;
pub mod style;
pub mod tree;
pub mod view;
mod window;

use std::collections::HashMap;
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use kurbo::Vec2;
use rustx_runtime::host::{Config, Hooks, HostError};
use serde_json::{Value as Json, json};
use winit::application::ApplicationHandler;
use winit::event::{
    ButtonSource, ElementState, Ime, MouseButton, MouseScrollDelta, StartCause, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use crate::tree::{Id, Tree};
use crate::view::{Edit, View};

/// Style sheets given before the window opens (the application's, built).
static SHEETS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The user-agent rules that are not element defaults in `style`.
pub(crate) const UA: &str = "body{margin:8px} html{color:var(--rx-fg,#000)}
    table{display:flex;flex-direction:column;border-spacing:0} thead,tbody,tfoot{display:flex;flex-direction:column}
    tr{display:flex} td,th{flex:1 1 0;padding:1px} th{font-weight:bold;text-align:center}
    :focus-visible{outline:2px solid #3b82f6;outline-offset:1px}
    input:focus-visible,textarea:focus-visible,select:focus-visible{outline-offset:0}";

/// Make `App::run` start this engine.
pub fn install() {
    rustx_runtime::engine::set_runner(run);
}

/// A style sheet every page of the window gets.
pub fn add_stylesheet(css: &str) {
    SHEETS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push(css.to_string());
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

/// The style sheets a document carries: its `<style>` text, and the files
/// its `<link rel="stylesheet">` name, read from `root`.
pub fn page_sheets(html: &str, root: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("<style") {
        let Some(open) = rest[at..].find('>') else {
            break;
        };
        let body = &rest[at + open + 1..];
        let Some(end) = body.find("</style>") else {
            break;
        };
        out.push(body[..end].to_string());
        rest = &body[end..];
    }
    let mut rest = html;
    while let Some(at) = rest.find("<link") {
        let tag_end = rest[at..].find('>').map_or(rest.len(), |e| at + e);
        let tag = &rest[at..tag_end];
        if tag.contains("stylesheet")
            && let Some(h) = tag.find("href=\"")
        {
            let href = &tag[h + 6..];
            let href = &href[..href.find('"').unwrap_or(href.len())];
            if !href.starts_with("http")
                && let Ok(text) = std::fs::read_to_string(root.join(href.trim_start_matches('/')))
            {
                out.push(text);
            }
        }
        rest = &rest[tag_end..];
    }
    out
}

/// A view with rustx's base sheet, the user-agent rules and `sheets`.
pub fn sheet_with(sheets: &[String]) -> css::Sheet {
    let mut sheet = css::Sheet::parse(&rustx_runtime::base::css_with(false));
    sheet.add(UA);
    for s in sheets {
        sheet.add(s);
    }
    sheet
}

/// The page laid out in CSS pixels and painted at `scale` device pixels each.
pub fn render(
    tree: &Tree,
    view: &mut View,
    renderer: &mut VelloCpuImageRenderer,
    physical: (u32, u32),
    scale: f64,
    out: &mut Vec<u8>,
) {
    view.layout(
        tree,
        (
            (physical.0 as f64 / scale) as f32,
            (physical.1 as f64 / scale) as f32,
        ),
    );
    paint(tree, view, renderer, physical, scale, out);
}

fn paint(
    tree: &Tree,
    view: &View,
    renderer: &mut VelloCpuImageRenderer,
    physical: (u32, u32),
    scale: f64,
    out: &mut Vec<u8>,
) {
    out.resize((physical.0 * physical.1 * 4) as usize, 0);
    renderer.resize(physical.0, physical.1);
    renderer.reset();
    renderer.render(
        |scene| view.paint(tree, scene, kurbo::Affine::scale(scale)),
        out,
    );
}

/// The DOM's name for a key.
fn key_name(key: &Key) -> String {
    match key {
        Key::Character(c) => c.to_string(),
        Key::Named(n) => format!("{n:?}"),
        _ => "Unidentified".into(),
    }
}

/// What a frame must redo.
#[derive(Default, Clone, Copy)]
struct Dirty {
    layout: bool,
    /// Hover, press or focus moved: restyled, laid out only if a box changed.
    style: bool,
    place: bool,
    paint: bool,
}

impl Dirty {
    fn any(&self) -> bool {
        self.layout || self.style || self.place || self.paint
    }
}

struct Engine {
    tree: Tree,
    view: View,
    tick: Box<dyn Fn()>,
    ids: Option<Vec<String>>,
    config: Config,
    window: Option<Arc<dyn Window>>,
    surface: Option<softbuffer::Surface<Arc<dyn Window>, Arc<dyn Window>>>,
    /// Paints only what changed since the last frame into `pixels`.
    painter: damage::Painter,
    pixels: Vec<u8>,
    /// The size `pixels` was painted at: 800×600 and 600×800 have the same
    /// length and different rows.
    pixels_size: (u32, u32),
    /// Vello on wgpu, when the window has a GPU to paint on.
    #[cfg(feature = "gpu")]
    gpu: Option<gpu::Gpu>,
    /// The screen reader's tree, while one listens.
    #[cfg(feature = "a11y")]
    access: Option<a11y::Access>,
    pointer: (f64, f64),
    pressed_on: Option<Id>,
    selecting: bool,
    /// The `<rx-editor>` focused last: the one toolbar buttons act on.
    last_rich: Option<Id>,
    modifiers: ModifiersState,
    last_click: Option<(Instant, Id, u32)>,
    seq: u64,
    /// A handler of the last event sent called `prevent_default`.
    prevented: bool,
    /// The last input event sent for a field, by runtime id: an older value
    /// the runtime writes back must not undo what was typed since.
    typed: HashMap<u64, u64>,
    dirty: Dirty,
    version: u64,
    size: (u32, u32),
    scale: f64,
    early: u32,
    cursor: style::Cursor,
    blink_from: Instant,
    window_focused: bool,
    /// Each field's earlier values and caret, for undo, and what undo took back.
    #[allow(clippy::type_complexity)]
    history: HashMap<Id, (Vec<(String, usize)>, Vec<(String, usize)>)>,
    last_typed: Instant,
    /// Elements focused once for their `autofocus`.
    autofocused: std::collections::HashSet<Id>,
    /// Where the focus was before an `autofocus` took it.
    focus_return: Vec<Id>,
    /// How the window opens (`Config::min_size`...), until it has.
    placement: Option<placement::Placement>,
    /// `remember_window`: where the window is, kept when it closes.
    remember: bool,
    /// `Config::zoom`, then `window::set_zoom`: CSS pixels drawn this much bigger.
    zoom: f64,
}

impl Engine {
    fn new(config: Config, hooks: Hooks, ids: Vec<String>) -> Engine {
        let mut engine = Engine {
            tree: Tree::new(&ids),
            view: View::new(),
            tick: hooks.on_tick,
            ids: Some(ids),
            config,
            window: None,
            surface: None,
            painter: damage::Painter::new(),
            #[cfg(feature = "gpu")]
            gpu: None,
            #[cfg(feature = "a11y")]
            access: None,
            pixels: Vec::new(),
            pixels_size: (0, 0),
            pointer: (-1.0, -1.0),
            pressed_on: None,
            selecting: false,
            last_rich: None,
            modifiers: ModifiersState::empty(),
            last_click: None,
            seq: 0,
            prevented: false,
            typed: HashMap::new(),
            dirty: Dirty {
                layout: true,
                ..Default::default()
            },
            version: 0,
            size: (0, 0),
            scale: 1.0,
            early: 6,
            cursor: style::Cursor::Default,
            blink_from: Instant::now(),
            window_focused: true,
            history: HashMap::new(),
            last_typed: Instant::now(),
            autofocused: std::collections::HashSet::new(),
            focus_return: Vec::new(),
            placement: None,
            remember: false,
            zoom: 1.0,
        };
        let plan = rustx_runtime::window::planned();
        engine.remember = plan.remember;
        engine.view.transparent = plan.transparent;
        engine.zoom = f64::from(plan.zoom);
        engine.view.canvas = plan
            .background
            .map(|(r, g, b)| peniko::Color::from_rgb8(r, g, b));
        engine.view.background = engine.view.canvas.unwrap_or(engine.view.background);
        engine.view.tint = plan
            .tint
            .map(|(r, g, b, a)| peniko::Color::from_rgba8(r, g, b, a));
        engine.view.corner_radius = f64::from(plan.corner_radius);
        engine.placement = Some(placement::Placement::new(&engine.config, plan));
        engine.view.root_dir = engine.config.root.clone();
        engine.load_sheets();
        engine
    }

    /// One rustx frame: the runtime runs, its commands are applied.
    fn frame(&mut self) {
        rustx_runtime::engine::frame_begun();
        (self.tick)();
        let mut ops = rustx_runtime::engine::take_typed_ops();
        // A value written back for a field, older than what was typed since.
        ops.retain(|op| match op {
            rustx_runtime::Op::SetProperty {
                node, name, ack, ..
            } if name == "value" => self.typed.get(node).is_none_or(|sent| *ack >= *sent),
            _ => true,
        });
        if self.tree.apply_ops(&ops) > 0 {
            if let Some(t) = self.tree.title.take() {
                rustx_runtime::window::set_title(&t);
            }
            if std::mem::take(&mut self.tree.styles_changed) {
                self.load_sheets();
            }
        }
        if self.tree.version != self.version {
            self.version = self.tree.version;
            self.dirty.layout = true;
        }
        // Pictures decoded off this thread: laid out at their sizes.
        if self.view.images_landed() {
            self.dirty.layout = true;
        }
        // `window::set_zoom`: laid out again at the new size.
        if let Some(zoom) = rustx_runtime::window::take_zoom() {
            self.zoom = f64::from(zoom);
            self.dirty.layout = true;
        }
        // Slots freed this frame may hold new elements already: nothing of
        // the old ones may stick to them.
        let mut lost_focus = false;
        let freed = std::mem::take(&mut self.tree.freed);
        self.focus_return.retain(|f| !freed.contains(f));
        for id in freed {
            self.view.forget(id);
            if self.last_rich == Some(id) {
                self.last_rich = None;
            }
            self.history.remove(&id);
            self.autofocused.remove(&id);
            if self.view.state.focus == Some(id) {
                self.view.state.focus = None;
                self.view.edit = None;
                lost_focus = true;
            }
            if self.view.menu.as_ref().is_some_and(|m| m.select == id) {
                self.view.menu = None;
            }
            self.view.state.hover.retain(|&h| h != id);
            self.view.state.active.retain(|&a| a != id);
            if self.pressed_on == Some(id) {
                self.pressed_on = None;
            }
        }
        if lost_focus && let Some(back) = self.focus_return.pop() {
            self.focus(Some(back));
        }
        // `autofocus`: an element that appears with it takes the keyboard, as
        // React's `autoFocus` does on mount; the focus goes back when it goes.
        if self.dirty.layout
            && let Some(a) = self
                .tree
                .descendants(self.tree.root)
                .into_iter()
                .find(|&n| {
                    !self.tree.get(n).is_text()
                        && self.tree.get(n).attr("autofocus").is_some()
                        && !self.autofocused.contains(&n)
                        && view::focusable(&self.tree, n)
                })
        {
            self.autofocused.insert(a);
            if let Some(f) = self.view.state.focus {
                self.focus_return.push(f);
            }
            self.focus(Some(a));
        }
        // The focused or edited node may be gone.
        if let Some(e) = &self.view.edit
            && !self.alive(e.node)
        {
            self.view.edit = None;
        }
        if let Some(f) = self.view.state.focus
            && !self.alive(f)
        {
            self.view.state.focus = None;
        }
    }

    fn alive(&self, id: Id) -> bool {
        let mut at = Some(id);
        let mut steps = 0;
        while let Some(n) = at {
            if n == self.tree.root {
                return true;
            }
            steps += 1;
            if steps > 10_000 {
                return false;
            }
            at = self.tree.parent_of(n);
        }
        false
    }

    /// The page's sheets, again: a `<style>` the runtime wrote changed.
    fn load_sheets(&mut self) {
        let mut sheets = SHEETS.lock().unwrap_or_else(|p| p.into_inner()).clone();
        sheets.push(self.tree.style_text());
        self.view.sheet = sheet_with(&sheets);
        self.dirty.layout = true;
    }

    fn record(&self, name: &str, node: Id, extra: &Json) -> Json {
        let n = self.tree.get(node);
        let rect = self.view.rect_of(node).unwrap_or_default();
        let mut r = json!({
            "kind": name, "x": self.pointer.0, "y": self.pointer.1,
            "local_x": self.pointer.0 - rect.x0, "local_y": self.pointer.1 - rect.y0,
            "width": rect.width(), "height": rect.height(),
            "button": 0, "delta_x": 0.0, "delta_y": 0.0,
            "value": n.attr("value").unwrap_or(""), "id": n.attr("id").unwrap_or(""),
            "key": "", "checked": n.attr("checked").is_some(),
            "shift": self.modifiers.shift_key(), "control": self.modifiers.control_key(),
            "alt": self.modifiers.alt_key(), "meta": self.modifiers.meta_key(),
        });
        if let (Some(o), Json::Object(e)) = (r.as_object_mut(), extra) {
            o.extend(e.clone());
        }
        r
    }

    /// Send `name` to every element at or above `node` that listens for it:
    /// the capture listeners (`onClickCapture`) from the root down, then the
    /// others nearest first, as the DOM does. Returns whether any listened;
    /// `self.prevented` says whether a handler called `prevent_default`.
    fn send(&mut self, node: Id, name: &str, extra: Json) -> bool {
        let mut any = false;
        let _ = rustx_runtime::engine::take_prevented();
        self.prevented = false;
        let target_id = self.tree.get(node).attr("id").unwrap_or("").to_string();
        let target_value = self.tree.get(node).attr("value").unwrap_or("").to_string();
        let mut up = Vec::new();
        let mut at = Some(node);
        while let Some(n) = at {
            up.push(n);
            at = self.tree.parent_of(n);
        }
        let capture = format!("{name}capture");
        let order: Vec<(Id, &str)> = up
            .iter()
            .rev()
            .map(|n| (*n, capture.as_str()))
            .chain(up.iter().map(|n| (*n, name)))
            .collect();
        for (n, kind) in order {
            let runtime = self.tree.get(n).runtime;
            if runtime == 0 || !self.tree.listening.contains(&(runtime, kind.to_string())) {
                continue;
            }
            let mut record = self.record(name, n, &extra);
            record["current_id"] = Json::from(self.tree.get(n).attr("id").unwrap_or(""));
            record["id"] = Json::from(target_id.clone());
            if extra.get("value").is_none() {
                record["value"] = Json::from(target_value.clone());
            }
            self.seq += 1;
            if matches!(name, "input" | "change") {
                self.typed.insert(runtime, self.seq);
            }
            any = true;
            let stopped = match rustx_runtime::protocol::json_to_value(&record, 0) {
                Ok(value) => rustx_runtime::engine::deliver(runtime, kind, &value, self.seq),
                Err(_) => false,
            };
            self.prevented |= rustx_runtime::engine::take_prevented();
            // `stop_propagation()`: no element further on hears it.
            if stopped {
                break;
            }
        }
        any
    }

    /// An event for one element only, as `mouseenter` is.
    fn send_only(&mut self, node: Id, name: &str) {
        let runtime = self.tree.get(node).runtime;
        if runtime != 0 && self.tree.listening.contains(&(runtime, name.to_string())) {
            let record = self.record(name, node, &json!({}));
            if let Ok(value) = rustx_runtime::protocol::json_to_value(&record, 0) {
                rustx_runtime::engine::event(runtime, name, &value, 0);
            }
        }
    }

    fn redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Restyle, lay out and paint what changed into `pixels`, at `w`x`h`
    /// device pixels: the window's frame, and a headless run's.
    fn render_frame(&mut self, w: u32, h: u32, scale: f64) {
        let scale = scale * self.zoom;
        if (w, h) != self.size || scale != self.scale {
            self.size = (w, h);
            self.scale = scale;
            self.dirty.layout = true;
        }
        let started = Instant::now();
        let viewport = ((w as f64 / scale) as f32, (h as f64 / scale) as f32);
        if self.dirty.style && !self.dirty.layout && !self.view.restyle_light(&self.tree) {
            self.dirty.layout = true;
        }
        if self.dirty.layout {
            self.view.layout(&self.tree, viewport);
            self.view.follow_caret(&self.tree);
        } else if self.dirty.place {
            self.view.place(&self.tree);
        }
        let laid = started.elapsed();
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &mut self.gpu {
            if self.pixels_size != (w, h) {
                // The GPU keeps no pixels here: only the size is remembered.
                self.pixels_size = (w, h);
                self.pixels = Vec::new();
                gpu.resize(w, h);
            }
            let (tree, view) = (&self.tree, &self.view);
            let scene = damage::record(w, h, |s| view.paint(tree, s, kurbo::Affine::scale(scale)));
            gpu.draw(scene, w, h);
            self.dirty = Dirty::default();
            return;
        }
        let fresh = self.pixels_size != (w, h);
        if fresh {
            self.pixels_size = (w, h);
            self.pixels = vec![0; (w * h * 4) as usize];
            self.painter.forget();
        }
        let (tree, view) = (&self.tree, &self.view);
        let scene = damage::record(w, h, |s| view.paint(tree, s, kurbo::Affine::scale(scale)));
        let painted = self
            .painter
            .paint(scene, w, h, if fresh { 0 } else { 1 }, &mut self.pixels);
        for (r, px) in self.painter.parts(&painted) {
            let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
            for (row, line) in px.chunks_exact(rw * 4).enumerate() {
                let at = ((y0 + row) * w as usize + x0) * 4;
                self.pixels[at..at + rw * 4].copy_from_slice(line);
            }
        }
        self.dirty = Dirty::default();
        if std::env::var_os("RUSTX_FRAME_LOG").is_some() {
            eprintln!(
                "rustx-view frame: {:.2} ms (layout {:.2}), {} boxes, {}x{}",
                started.elapsed().as_secs_f64() * 1000.0,
                laid.as_secs_f64() * 1000.0,
                self.view.placed.len(),
                w,
                h
            );
        }
    }

    fn paint(&mut self) {
        let Some(window) = &self.window else { return };
        let size = window.surface_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        self.render_frame(w, h, window.scale_factor());
        #[cfg(feature = "a11y")]
        if let Some(access) = &mut self.access {
            access.update(&self.tree, &self.view, self.scale);
        }
        #[cfg(feature = "gpu")]
        if self.gpu.is_some() {
            return;
        }
        let Some(surface) = &mut self.surface else {
            return;
        };
        let (Some(width), Some(height)) = (NonZeroU32::new(w), NonZeroU32::new(h)) else {
            return;
        };
        let _ = surface.resize(width, height);
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        for (px, rgba) in buffer.iter_mut().zip(self.pixels.as_chunks::<4>().0) {
            // Premultiplied, as vello paints it; the top byte is alpha,
            // which a transparent (32-bit) window hands to the compositor.
            *px = (rgba[3] as u32) << 24
                | (rgba[0] as u32) << 16
                | (rgba[1] as u32) << 8
                | rgba[2] as u32;
        }
        let _ = buffer.present();
        // `RUSTX_VIEW_SHOT=frame.ppm`: what was painted, as an image file.
        if let Some(path) = std::env::var_os("RUSTX_VIEW_SHOT") {
            let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
            for p in self.pixels.as_chunks::<4>().0 {
                ppm.extend_from_slice(&p[..3]);
            }
            let _ = std::fs::write(path, ppm);
        }
    }

    /// The node and its ancestors: what `:hover` and `:active` match.
    fn chain(&self, node: Option<Id>) -> Vec<Id> {
        let mut out = Vec::new();
        let mut at = node;
        while let Some(n) = at {
            out.push(n);
            at = self.tree.parent_of(n);
        }
        out
    }

    fn pointer_moved(&mut self) {
        if let Some(m) = self.view.menu.as_mut() {
            let row = m
                .row_at(self.pointer.0, self.pointer.1)
                .filter(|&i| !m.options[i].1);
            if row.is_some() && row != m.hover {
                m.hover = row;
                self.dirty.paint = true;
                self.redraw();
            }
            return;
        }
        let hit = self.view.hit(&self.tree, self.pointer.0, self.pointer.1);
        let chain = self.chain(hit);
        if chain != self.view.state.hover {
            let old = std::mem::replace(&mut self.view.state.hover, chain.clone());
            for &n in old.iter().filter(|n| !chain.contains(n)) {
                if self.alive(n) {
                    self.send_only(n, "mouseleave");
                }
            }
            for &n in chain.iter().filter(|n| !old.contains(n)) {
                self.send_only(n, "mouseenter");
            }
            if self.view.sheet.stateful {
                self.dirty.style = true;
                self.redraw();
            }
            self.set_cursor(hit);
        }
        if let Some(n) = hit {
            self.send(n, "mousemove", json!({}));
        }
        // Dragging across a rich text editor selects.
        if self.selecting
            && let Some(node) = self.rich_focus()
            && let Some(p) = self.view.rich_hit(node, self.pointer.0, self.pointer.1)
            && let Some(r) = self.view.rich.get_mut(&node)
            && r.editor.selection.focus != p
        {
            let anchor = r.editor.selection.anchor;
            r.editor.select(anchor, p);
            self.dirty.paint = true;
            self.redraw();
        }
        // Dragging across a field selects.
        if self.selecting
            && let Some(e) = self.view.edit.clone()
            && let Some(i) =
                self.view
                    .field_index(&self.tree, e.node, self.pointer.0, self.pointer.1)
        {
            if let Some(edit) = self.view.edit.as_mut() {
                edit.caret = i;
            }
            self.view.follow_caret(&self.tree);
            self.dirty.paint = true;
            self.redraw();
        }
    }

    fn set_cursor(&mut self, hit: Option<Id>) {
        let mut cursor = hit
            .and_then(|n| self.view.style(n).map(|s| s.text.cursor))
            .unwrap_or_default();
        if let Some(n) = hit
            && cursor == style::Cursor::Default
            && view::editable(&self.tree, n)
        {
            cursor = style::Cursor::Text;
        }
        if cursor == self.cursor {
            return;
        }
        self.cursor = cursor;
        use winit::cursor::CursorIcon as C;
        let icon = match cursor {
            style::Cursor::Default => C::Default,
            style::Cursor::Pointer => C::Pointer,
            style::Cursor::Text => C::Text,
            style::Cursor::Move => C::Move,
            style::Cursor::NotAllowed => C::NotAllowed,
            style::Cursor::Grab => C::Grab,
            style::Cursor::ResizeRow => C::RowResize,
            style::Cursor::ResizeCol => C::ColResize,
        };
        if let Some(w) = &self.window {
            w.set_cursor(icon.into());
        }
    }

    /// The nearest element at or above `node` that takes the keyboard.
    fn focus_target(&self, node: Id) -> Option<Id> {
        self.chain(Some(node))
            .into_iter()
            .find(|&n| view::focusable(&self.tree, n))
    }

    fn focus(&mut self, target: Option<Id>) {
        if self.view.state.focus == target {
            return;
        }
        if let Some(old) = self.view.state.focus
            && self.alive(old)
        {
            if self.view.edit.as_ref().is_some_and(|e| e.node == old) {
                self.send(old, "change", json!({}));
            }
            self.send(old, "blur", json!({}));
            self.send(old, "focusout", json!({}));
        }
        self.view.state.focus = target;
        self.view.edit = None;
        if let Some(t) = target {
            if view::editable(&self.tree, t) {
                let len = self.tree.get(t).attr("value").map_or(0, str::len);
                self.view.edit = Some(Edit {
                    node: t,
                    caret: len,
                    anchor: len,
                    shift: 0.0,
                });
            }
            self.send(t, "focus", json!({}));
            self.send(t, "focusin", json!({}));
        }
        if let Some(t) = target.filter(|t| self.view.rich.contains_key(t)) {
            self.last_rich = Some(t);
        }
        self.ime(self.view.edit.is_some() || self.rich_focus().is_some());
        self.blink();
        self.dirty.style = true;
        self.redraw();
    }

    /// `window::print()`: the page as the window shows it, as a PNG in the
    /// temporary folder, handed to the system's print dialog beside the
    /// window. One picture: CSS page breaks and `@media print` are not
    /// applied.
    fn print(&mut self) {
        let Some(window) = &self.window else { return };
        let size = window.surface_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let scale = window.scale_factor() * self.zoom;
        let (tree, view) = (&self.tree, &self.view);
        let scene = damage::record(w, h, |s| view.paint(tree, s, kurbo::Affine::scale(scale)));
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        {
            use anyrender::ImageRenderer;
            let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(w, h);
            renderer.render(|p| scene.replay(p, kurbo::Affine::IDENTITY), &mut pixels);
        }
        let file = std::env::temp_dir().join(format!("rustx-print-{}.png", std::process::id()));
        if let Err(why) = headless::write_png(&file.to_string_lossy(), w, h, &pixels) {
            eprintln!("rustx-view: the page could not be printed: {why}");
            return;
        }
        std::thread::spawn(move || {
            if let Err(why) = rustx_os::print::dialog(&file) {
                eprintln!("rustx-view: the page could not be printed: {why}");
            }
        });
    }

    /// The caret shows again, from the start of its blink.
    fn blink(&mut self) {
        self.blink_from = Instant::now();
        self.view.caret_on = true;
    }

    fn ime(&self, on: bool) {
        use winit::dpi::{LogicalPosition, LogicalSize};
        use winit::window::{ImeCapabilities, ImeEnableRequest, ImeRequest, ImeRequestData};
        let Some(w) = &self.window else { return };
        if !on {
            let _ = w.request_ime_update(ImeRequest::Disable);
            return;
        }
        // The field being typed in, so the system puts its candidate
        // window under it rather than at the corner of the window.
        let field = self
            .view
            .edit
            .as_ref()
            .map(|edit| edit.node)
            .or_else(|| self.rich_focus())
            .and_then(|node| self.view.rect_of(node));
        let data = match field {
            Some(rect) => ImeRequestData::default().with_cursor_area(
                LogicalPosition::new(rect.x0 * self.zoom, rect.y0 * self.zoom).into(),
                LogicalSize::new(rect.width() * self.zoom, rect.height() * self.zoom).into(),
            ),
            None => ImeRequestData::default(),
        };
        // A capability asked for must come with its value, and the other
        // way round (winit refuses the request otherwise).
        let caps = if field.is_some() {
            ImeCapabilities::new().with_cursor_area()
        } else {
            ImeCapabilities::new()
        };
        if let Some(enable) = ImeEnableRequest::new(caps, data.clone()) {
            // Already on: the system says so, and the area is updated instead.
            if w.request_ime_update(ImeRequest::Enable(enable)).is_err() {
                let _ = w.request_ime_update(ImeRequest::Update(data));
            }
        }
    }

    /// Every element Tab can reach, in document order.
    fn tab_order(&self) -> Vec<Id> {
        let tabindex = |n: Id| {
            self.tree
                .get(n)
                .attr("tabindex")
                .and_then(|t| t.trim().parse::<i32>().ok())
                .unwrap_or(0)
        };
        let mut order: Vec<Id> = self
            .tree
            .descendants(self.tree.root)
            .into_iter()
            .filter(|&n| {
                !self.tree.get(n).is_text()
                    && view::focusable(&self.tree, n)
                    && tabindex(n) >= 0
                    && self.view.rect_of(n).is_some()
            })
            .collect();
        // Positive `tabindex` first, in its order; then the rest, in the document's.
        order.sort_by_key(|&n| match tabindex(n) {
            0 => i32::MAX,
            t => t,
        });
        order
    }

    /// Replace the selection in the field being edited with `text`.
    fn type_text(&mut self, text: &str) {
        if let Some(node) = self.rich_focus() {
            self.rich_do(node, |e| e.commit(text));
            return;
        }
        let Some(mut e) = self.view.edit.clone() else {
            return;
        };
        let node = self.tree.get(e.node);
        let mut value = node.attr("value").unwrap_or("").to_string();
        let max = node.attr("maxlength").and_then(|m| m.parse::<usize>().ok());
        let text: String = if node.tag == "textarea" {
            text.to_string()
        } else {
            text.replace(['\n', '\r'], " ")
        };
        let sel = e.selection();
        let sel = sel.start.min(value.len())..sel.end.min(value.len());
        if let Some(max) = max
            && value.chars().count() - value[sel.clone()].chars().count() + text.chars().count()
                > max
        {
            return;
        }
        value.replace_range(sel.clone(), &text);
        e.caret = sel.start + text.len();
        e.anchor = e.caret;
        self.set_value(e, value);
    }

    fn set_value(&mut self, e: Edit, value: String) {
        let node = e.node;
        let old = self.tree.get(node).attr("value").unwrap_or("").to_string();
        if old != value {
            // Typing in one go is one step to undo.
            let now = Instant::now();
            let (undo, redo) = self.history.entry(node).or_default();
            if now.duration_since(self.last_typed) > Duration::from_millis(600)
                || undo.is_empty()
                || value.ends_with(' ')
            {
                let caret = self
                    .view
                    .edit
                    .as_ref()
                    .filter(|x| x.node == node)
                    .map_or(old.len(), |x| x.caret);
                undo.push((old, caret));
                if undo.len() > 200 {
                    undo.remove(0);
                }
            }
            redo.clear();
            self.last_typed = now;
        }
        self.put_value(e, value);
    }

    /// Ctrl+Z (`back`) or Ctrl+Y: the field's value one step back or forth.
    fn undo(&mut self, mut e: Edit, back: bool) {
        let current = self
            .tree
            .get(e.node)
            .attr("value")
            .unwrap_or("")
            .to_string();
        let Some((undo, redo)) = self.history.get_mut(&e.node) else {
            return;
        };
        let (from, to) = if back { (undo, redo) } else { (redo, undo) };
        let Some((value, caret)) = from.pop() else {
            return;
        };
        to.push((current, e.caret));
        e.caret = caret.min(value.len());
        e.anchor = e.caret;
        self.put_value(e, value);
    }

    fn put_value(&mut self, e: Edit, value: String) {
        let node = e.node;
        self.blink();
        self.tree.set_attr(node, "value", Some(&value));
        self.view.edit = Some(e);
        self.send(node, "input", json!({ "value": value }));
        self.dirty.layout = true;
        self.redraw();
    }

    /// The focused `<rx-editor>`, if one is.
    fn rich_focus(&self) -> Option<Id> {
        self.view
            .state
            .focus
            .filter(|f| self.view.rich.contains_key(f))
    }

    /// Run `f` on `<rx-editor>` `node`'s document. A change of the document
    /// sends `input` with its HTML; the editor alone is laid out again, and
    /// the page only if its height changed.
    fn rich_do(&mut self, node: Id, f: impl FnOnce(&mut rustx_ui::editor::Editor)) {
        let Some(r) = self.view.rich.get_mut(&node) else {
            return;
        };
        let (version, selection, preedit) = (
            r.editor.version,
            r.editor.selection,
            r.editor.preedit.clone(),
        );
        f(&mut r.editor);
        let changed = r.editor.version != version;
        let moved = r.editor.selection != selection;
        let relaid = changed || r.editor.preedit != preedit;
        if relaid && self.view.rich_changed(node) {
            self.dirty.layout = true;
        }
        // The HTML of the blocks laid out again, the rest as it was.
        let html = changed
            .then(|| {
                self.view.rich.get_mut(&node).map(|r| {
                    r.html = r.to_html();
                    r.html.clone()
                })
            })
            .flatten();
        if let Some(value) = html {
            self.send(node, "input", json!({ "value": value }));
        }
        if relaid || moved {
            self.blink();
            self.dirty.paint = true;
            self.redraw();
        }
    }

    /// A toolbar button's `data-rx-command`, on the editor it names
    /// (`data-rx-for`, an id) or the one focused last.
    fn rich_command(&mut self, button: Id) {
        use rustx_ui::editor::{BlockKind, Mark};
        let el = self.tree.get(button);
        let command = el.attr("data-rx-command").unwrap_or("").to_string();
        let href = el.attr("data-rx-href").map(str::to_string);
        let named = el.attr("data-rx-for").and_then(|id| {
            self.tree
                .descendants(self.tree.root)
                .into_iter()
                .find(|&n| self.tree.get(n).attr("id") == Some(id))
        });
        let Some(node) = named
            .or(self.last_rich)
            .filter(|n| self.view.rich.contains_key(n))
        else {
            return;
        };
        self.rich_do(node, |e| match command.as_str() {
            "bold" => e.toggle_mark(Mark::Bold),
            "italic" => e.toggle_mark(Mark::Italic),
            "underline" => e.toggle_mark(Mark::Underline),
            "code" => e.toggle_mark(Mark::Code),
            "h1" => e.set_block(BlockKind::Heading(1)),
            "h2" => e.set_block(BlockKind::Heading(2)),
            "h3" => e.set_block(BlockKind::Heading(3)),
            "paragraph" => e.set_block(BlockKind::Paragraph),
            "bullet" => e.set_block(BlockKind::Bullet),
            "ordered" => e.set_block(BlockKind::Ordered),
            "quote" => e.set_block(BlockKind::Quote),
            "codeblock" => e.set_block(BlockKind::Code),
            "undo" => {
                e.undo();
            }
            "redo" => {
                e.redo();
            }
            "link" => e.set_link(href.as_deref().filter(|h| !h.is_empty())),
            _ => {}
        });
        if self.view.state.focus != Some(node) {
            self.focus(Some(node));
        }
    }

    /// Keys the focused `<rx-editor>` handles; returns whether it did.
    fn rich_key(&mut self, key: &Key, text: Option<&str>) -> bool {
        use rustx_ui::editor::{Mark, Pos};
        let Some(node) = self.rich_focus() else {
            return false;
        };
        let shift = self.modifiers.shift_key();
        let control = self.modifiers.control_key() || self.modifiers.meta_key();
        let Some(r) = self.view.rich.get(&node) else {
            return false;
        };
        let sel = r.editor.selection;
        let block_len = |b: usize| r.editor.blocks[b].len();
        // Where the caret goes, for keys that only move it.
        let to = match key {
            Key::Named(n @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
                Some(r.vertical(sel.focus, *n == NamedKey::ArrowDown))
            }
            Key::Named(NamedKey::Home) if control => Some(Pos::new(0, 0)),
            Key::Named(NamedKey::End) if control => Some(Pos::new(
                r.editor.blocks.len() - 1,
                block_len(r.editor.blocks.len() - 1),
            )),
            Key::Named(NamedKey::Home) => Some(Pos::new(sel.focus.block, 0)),
            Key::Named(NamedKey::End) => {
                Some(Pos::new(sel.focus.block, block_len(sel.focus.block)))
            }
            _ => None,
        };
        if let Some(p) = to {
            self.rich_do(node, |e| e.select(if shift { sel.anchor } else { p }, p));
            return true;
        }
        match key {
            Key::Named(NamedKey::Backspace) => self.rich_do(node, |e| e.delete_backward()),
            Key::Named(NamedKey::Delete) => self.rich_do(node, |e| e.delete_forward()),
            Key::Named(NamedKey::Enter) => self.rich_do(node, |e| e.enter()),
            Key::Named(k @ (NamedKey::ArrowLeft | NamedKey::ArrowRight)) => {
                let right = *k == NamedKey::ArrowRight;
                self.rich_do(node, |e| e.move_horizontal(right, shift));
            }
            Key::Character(c) if control => match c.to_lowercase().as_str() {
                "b" => self.rich_do(node, |e| e.toggle_mark(Mark::Bold)),
                "i" => self.rich_do(node, |e| e.toggle_mark(Mark::Italic)),
                "u" => self.rich_do(node, |e| e.toggle_mark(Mark::Underline)),
                "e" => self.rich_do(node, |e| e.toggle_mark(Mark::Code)),
                "a" => self.rich_do(node, |e| e.select_all()),
                "z" if shift => self.rich_do(node, |e| {
                    e.redo();
                }),
                "z" => self.rich_do(node, |e| {
                    e.undo();
                }),
                "y" => self.rich_do(node, |e| {
                    e.redo();
                }),
                "c" | "x" => {
                    let cut = c.to_lowercase() == "x";
                    let text = r.editor.selected_text();
                    if !text.is_empty() {
                        let _ = rustx_os::clipboard::set_text(&text);
                        if cut {
                            self.rich_do(node, |e| e.delete_selected());
                        }
                    }
                }
                "v" => {
                    if let Ok(t) = rustx_os::clipboard::text() {
                        self.rich_do(node, |e| e.insert_text(&t));
                    }
                }
                _ => return false,
            },
            Key::Named(NamedKey::Tab | NamedKey::Escape) => return false,
            _ => match text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                Some(t) if !control => self.rich_do(node, |e| e.insert_text(t)),
                _ => return false,
            },
        }
        true
    }

    /// Keys a focused field handles; returns whether it did.
    fn edit_key(&mut self, key: &Key, text: Option<&str>) -> bool {
        let Some(mut e) = self.view.edit.clone() else {
            return false;
        };
        let value = self
            .tree
            .get(e.node)
            .attr("value")
            .unwrap_or("")
            .to_string();
        e.caret = e.caret.min(value.len());
        e.anchor = e.anchor.min(value.len());
        let multiline = self.tree.get(e.node).tag == "textarea";
        let shift = self.modifiers.shift_key();
        let control = self.modifiers.control_key() || self.modifiers.meta_key();
        let prev = |i: usize| value[..i].char_indices().next_back().map_or(0, |(p, _)| p);
        let next = |i: usize| value[i..].chars().next().map_or(i, |c| i + c.len_utf8());
        let word_left = |i: usize| {
            let t = value[..i].trim_end();
            t.rfind(char::is_whitespace).map_or(0, |p| p + 1)
        };
        let word_right = |i: usize| {
            let rest = &value[i..];
            let skip = rest.len() - rest.trim_start().len();
            let rest = &rest[skip..];
            i + skip + rest.find(char::is_whitespace).unwrap_or(rest.len())
        };
        let moved = |e: &mut Edit, to: usize| {
            e.caret = to;
            if !shift {
                e.anchor = to;
            }
        };
        let remove = |this: &mut Self, mut e: Edit, range: std::ops::Range<usize>| {
            if range.is_empty() {
                return;
            }
            let mut v = value.clone();
            v.replace_range(range.clone(), "");
            e.caret = range.start;
            e.anchor = range.start;
            this.set_value(e, v);
        };
        match key {
            Key::Named(NamedKey::ArrowLeft) => {
                let sel = e.selection();
                let to = if !shift && !sel.is_empty() {
                    sel.start
                } else if control {
                    word_left(e.caret)
                } else {
                    prev(e.caret)
                };
                moved(&mut e, to);
            }
            Key::Named(NamedKey::ArrowRight) => {
                let sel = e.selection();
                let to = if !shift && !sel.is_empty() {
                    sel.end
                } else if control {
                    word_right(e.caret)
                } else {
                    next(e.caret)
                };
                moved(&mut e, to);
            }
            Key::Named(NamedKey::Home) => {
                let to = if multiline {
                    value[..e.caret].rfind('\n').map_or(0, |p| p + 1)
                } else {
                    0
                };
                moved(&mut e, to);
            }
            Key::Named(NamedKey::End) => {
                let to = if multiline {
                    value[e.caret..]
                        .find('\n')
                        .map_or(value.len(), |p| e.caret + p)
                } else {
                    value.len()
                };
                moved(&mut e, to);
            }
            Key::Named(NamedKey::Backspace) => {
                let sel = e.selection();
                let range = if !sel.is_empty() {
                    sel
                } else if control {
                    word_left(e.caret)..e.caret
                } else {
                    prev(e.caret)..e.caret
                };
                remove(self, e, range);
                return true;
            }
            Key::Named(NamedKey::Delete) => {
                let sel = e.selection();
                let range = if !sel.is_empty() {
                    sel
                } else if control {
                    e.caret..word_right(e.caret)
                } else {
                    e.caret..next(e.caret)
                };
                remove(self, e, range);
                return true;
            }
            Key::Named(NamedKey::Enter) if multiline => {
                self.type_text("\n");
                return true;
            }
            Key::Named(k @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) if multiline => {
                let dir = if *k == NamedKey::ArrowUp { -1.0 } else { 1.0 };
                let Some(to) = self.view.caret_line(&self.tree, dir) else {
                    return false;
                };
                moved(&mut e, to);
            }
            Key::Named(k @ (NamedKey::ArrowUp | NamedKey::ArrowDown))
                if self.tree.get(e.node).attr("type") == Some("number") =>
            {
                let n = self.tree.get(e.node);
                let read = |a: &str| n.attr(a).and_then(|v| v.parse::<f64>().ok());
                let step = read("step").unwrap_or(1.0);
                let next = value.trim().parse::<f64>().unwrap_or(0.0)
                    + if *k == NamedKey::ArrowUp { step } else { -step };
                let next = next
                    .max(read("min").unwrap_or(f64::MIN))
                    .min(read("max").unwrap_or(f64::MAX));
                let text = if next.fract() == 0.0 {
                    format!("{next}")
                } else {
                    format!("{next:.4}").trim_end_matches('0').to_string()
                };
                e.caret = text.len();
                e.anchor = e.caret;
                self.set_value(e, text);
                return true;
            }
            Key::Character(c) if control => match c.to_lowercase().as_str() {
                "z" => {
                    self.undo(e, !shift);
                    return true;
                }
                "y" => {
                    self.undo(e, false);
                    return true;
                }
                "a" => {
                    e.anchor = 0;
                    e.caret = value.len();
                }
                "c" | "x" => {
                    let sel = e.selection();
                    if !sel.is_empty() && self.tree.get(e.node).attr("type") != Some("password") {
                        let _ = rustx_os::clipboard::set_text(&value[sel]);
                        if c.eq_ignore_ascii_case("x") {
                            self.type_text("");
                        }
                    }
                    return true;
                }
                "v" => {
                    if let Ok(t) = rustx_os::clipboard::text() {
                        self.type_text(&t);
                    }
                    return true;
                }
                _ => return false,
            },
            _ => {
                if let Some(t) = text
                    && !control
                    && !t.is_empty()
                    && !t.chars().any(char::is_control)
                {
                    self.type_text(t);
                    return true;
                }
                return false;
            }
        }
        self.view.edit = Some(e);
        self.view.follow_caret(&self.tree);
        self.blink();
        self.dirty.paint = true;
        self.redraw();
        true
    }

    /// What a screen reader asked: its first tree, a click, the focus.
    #[cfg(feature = "a11y")]
    fn reader(&mut self) {
        let Some(access) = &self.access else { return };
        for request in access.asked() {
            match request {
                a11y::Request::Tree => {
                    let scale = self.window.as_ref().map_or(1.0, |w| w.scale_factor()) * self.zoom;
                    if let Some(access) = &mut self.access {
                        access.update(&self.tree, &self.view, scale);
                    }
                }
                a11y::Request::Focus(id) if self.alive(id) => self.focus(Some(id)),
                a11y::Request::Click(id) if self.alive(id) => {
                    if view::is_check(&self.tree, id) {
                        self.activate(id);
                    }
                    self.send(id, "click", json!({}));
                    self.follow_link(id);
                }
                _ => {}
            }
        }
    }

    /// A click's effect on form controls: a box ticked, a label's field.
    fn activate(&mut self, node: Id) {
        // A label acts on its field: the one it names, or the one inside it.
        let label = self
            .chain(Some(node))
            .into_iter()
            .find(|&n| self.tree.get(n).tag == "label");
        let mut target = node;
        if !view::is_check(&self.tree, node)
            && let Some(l) = label
        {
            let named = self.tree.get(l).attr("for").map(str::to_string);
            let inner = self.tree.descendants(l).into_iter().find(|&d| {
                matches!(
                    self.tree.get(d).tag.as_str(),
                    "input" | "textarea" | "select"
                )
            });
            let by_id = named.and_then(|id| {
                self.tree
                    .descendants(self.tree.root)
                    .into_iter()
                    .find(|&d| self.tree.get(d).attr("id") == Some(id.as_str()))
            });
            if let Some(f) = by_id.or(inner) {
                target = f;
                if !view::is_check(&self.tree, f) {
                    self.focus(Some(f));
                }
            }
        }
        if view::is_check(&self.tree, target) && self.tree.get(target).attr("disabled").is_none() {
            let radio = self.tree.get(target).attr("type") == Some("radio");
            let checked = self.tree.get(target).attr("checked").is_some();
            if radio && checked {
                return;
            }
            if radio && let Some(name) = self.tree.get(target).attr("name").map(str::to_string) {
                for other in self.tree.descendants(self.tree.root) {
                    if other != target
                        && self.tree.get(other).attr("name") == Some(name.as_str())
                        && view::is_check(&self.tree, other)
                    {
                        self.tree.set_attr(other, "checked", None);
                    }
                }
            }
            self.tree
                .set_attr(target, "checked", if checked { None } else { Some("") });
            let now = !checked;
            self.send(target, "input", json!({ "checked": now }));
            self.send(target, "change", json!({ "checked": now }));
            self.dirty.layout = true;
            self.redraw();
        }
    }

    fn submit(&mut self, from: Id) {
        if let Some(form) = self
            .chain(Some(from))
            .into_iter()
            .find(|&n| self.tree.get(n).tag == "form")
        {
            self.send(form, "submit", json!({}));
        }
    }

    fn key(&mut self, key: Key, text: Option<String>, pressed: bool) {
        let target = self.view.state.focus.unwrap_or_else(|| self.tree.body());
        let name = key_name(&key);
        if !pressed {
            self.send(target, "keyup", json!({ "key": name }));
            return;
        }
        self.send(target, "keydown", json!({ "key": name }));
        // `prevent_default()` on the key: it is not typed, and it moves nothing.
        if self.prevented {
            return;
        }
        if self.menu_key(&key) {
            return;
        }
        if self.rich_key(&key, text.as_deref()) {
            return;
        }
        if self.edit_key(&key, text.as_deref()) {
            return;
        }
        // A closed select: the arrows choose, Space, Enter or Alt+Down open it.
        if self.tree.get(target).tag == "select" && self.view.state.focus == Some(target) {
            match &key {
                Key::Named(NamedKey::ArrowDown) if self.modifiers.alt_key() => {
                    self.open_menu(target);
                    return;
                }
                Key::Named(k @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
                    if self.view.open_menu(&self.tree, target)
                        && let Some(mut m) = self.view.menu.take()
                    {
                        m.step(if *k == NamedKey::ArrowUp { -1 } else { 1 });
                        if let Some(i) = m.hover.filter(|&i| Some(i) != m.chosen) {
                            self.choose(target, m.options[i].0.clone());
                        }
                    }
                    return;
                }
                Key::Named(NamedKey::Enter) => {
                    self.open_menu(target);
                    return;
                }
                Key::Character(c) if c == " " => {
                    self.open_menu(target);
                    return;
                }
                _ => {}
            }
        }
        match key {
            Key::Named(NamedKey::Tab) => {
                let order = self.tab_order();
                if order.is_empty() {
                    return;
                }
                let at = self
                    .view
                    .state
                    .focus
                    .and_then(|f| order.iter().position(|&n| n == f));
                let next = match (at, self.modifiers.shift_key()) {
                    (Some(i), false) => order[(i + 1) % order.len()],
                    (Some(i), true) => order[(i + order.len() - 1) % order.len()],
                    (None, false) => order[0],
                    (None, true) => order[order.len() - 1],
                };
                self.focus(Some(next));
                self.view.state.focus_visible = true;
                self.scroll_into_view(next);
            }
            Key::Named(NamedKey::Enter) => {
                let tag = self.tree.get(target).tag.clone();
                if tag == "input" {
                    self.send(target, "change", json!({}));
                    self.submit(target);
                } else if matches!(tag.as_str(), "button" | "a")
                    || self.tree.get(target).attr("role") == Some("button")
                {
                    self.send(target, "click", json!({}));
                    self.follow_link(target);
                }
            }
            Key::Character(c) if c == " " => {
                if view::is_check(&self.tree, target) {
                    self.activate(target);
                    self.send(target, "click", json!({}));
                } else if self.tree.get(target).tag == "button" {
                    self.send(target, "click", json!({}));
                } else if self.view.state.focus.is_none() {
                    let page = self.view.viewport.1 as f64 * 0.8;
                    let under = self
                        .view
                        .hit(&self.tree, self.pointer.0, self.pointer.1)
                        .unwrap_or(target);
                    self.scroll(under, Vec2::new(0.0, page));
                }
            }
            // Escape keeps the focus, as in browsers: the page decides what it closes.
            Key::Named(NamedKey::Escape) => {}
            Key::Named(
                n @ (NamedKey::PageDown
                | NamedKey::PageUp
                | NamedKey::ArrowDown
                | NamedKey::ArrowUp
                | NamedKey::Home
                | NamedKey::End),
            ) => {
                let page = self.view.viewport.1 as f64 * 0.8;
                let dy = match n {
                    NamedKey::PageDown => page,
                    NamedKey::PageUp => -page,
                    NamedKey::ArrowDown => 40.0,
                    NamedKey::ArrowUp => -40.0,
                    NamedKey::Home => -1e9,
                    _ => 1e9,
                };
                let under = self
                    .view
                    .hit(&self.tree, self.pointer.0, self.pointer.1)
                    .unwrap_or(target);
                self.scroll(under, Vec2::new(0.0, dy));
            }
            _ => {}
        }
    }

    fn open_menu(&mut self, select: Id) {
        if self.tree.get(select).attr("disabled").is_none()
            && self.view.open_menu(&self.tree, select)
        {
            self.dirty.paint = true;
            self.redraw();
        }
    }

    fn close_menu(&mut self) {
        if self.view.menu.take().is_some() {
            self.dirty.paint = true;
            self.redraw();
        }
    }

    /// A select's value chosen: written, and `input` and `change` sent.
    fn choose(&mut self, select: Id, value: String) {
        self.tree.set_attr(select, "value", Some(&value));
        self.send(select, "input", json!({ "value": value }));
        self.send(select, "change", json!({ "value": value }));
        self.dirty.layout = true;
        self.redraw();
    }

    /// Keys while a select's list is open; returns whether they were its.
    fn menu_key(&mut self, key: &Key) -> bool {
        let Some(m) = self.view.menu.as_mut() else {
            return false;
        };
        match key {
            Key::Named(NamedKey::ArrowDown) => m.step(1),
            Key::Named(NamedKey::ArrowUp) => m.step(-1),
            Key::Named(NamedKey::Home) => {
                m.hover = None;
                m.step(1);
            }
            Key::Named(NamedKey::End) => {
                m.hover = None;
                m.step(-1);
            }
            Key::Named(NamedKey::Enter) => {
                let picked = m
                    .hover
                    .filter(|&i| !m.options[i].1)
                    .map(|i| (m.select, m.options[i].0.clone()));
                self.close_menu();
                if let Some((select, value)) = picked {
                    self.choose(select, value);
                }
                return true;
            }
            Key::Character(c) if c == " " => {
                let picked = m
                    .hover
                    .filter(|&i| !m.options[i].1)
                    .map(|i| (m.select, m.options[i].0.clone()));
                self.close_menu();
                if let Some((select, value)) = picked {
                    self.choose(select, value);
                }
                return true;
            }
            Key::Named(NamedKey::Escape | NamedKey::Tab) => {
                self.close_menu();
                return true;
            }
            _ => return true,
        }
        self.dirty.paint = true;
        self.redraw();
        true
    }

    /// A link's default action: a page of the app, or the system's browser.
    fn follow_link(&mut self, from: Id) {
        let Some(a) = self
            .chain(Some(from))
            .into_iter()
            .find(|&n| self.tree.get(n).tag == "a")
        else {
            return;
        };
        let Some(href) = self.tree.get(a).attr("href").map(str::to_string) else {
            return;
        };
        if let Some(anchor) = href.strip_prefix('#') {
            if let Some(t) = self
                .tree
                .descendants(self.tree.root)
                .into_iter()
                .find(|&n| !anchor.is_empty() && self.tree.get(n).attr("id") == Some(anchor))
            {
                self.scroll_into_view(t);
            }
        } else if href.contains("://") || href.starts_with("mailto:") || href.starts_with("tel:") {
            let _ = rustx_os::shell::open_url(&href);
        } else if !href.is_empty() && !href.starts_with("javascript:") {
            rustx_runtime::router::navigate(href);
        }
    }

    fn scroll(&mut self, node: Id, delta: Vec2) {
        if let Some(scroller) = self.view.scroll_by(&self.tree, node, delta) {
            // `scroll_by` moved what was placed: a paint is enough.
            self.dirty.paint = true;
            self.redraw();
            // `scroll` goes to the box that moved, as in the DOM.
            self.send(scroller, "scroll", json!({}));
        }
    }

    /// Scroll the boxes around `node` so it can be seen.
    fn scroll_into_view(&mut self, node: Id) {
        let Some(r) = self.view.rect_of(node) else {
            return;
        };
        let h = self.view.viewport.1 as f64;
        if r.y0 < 0.0 {
            self.scroll(node, Vec2::new(0.0, r.y0 - 8.0));
        } else if r.y1 > h {
            self.scroll(node, Vec2::new(0.0, r.y1 - h + 8.0));
        }
    }

    fn button(&mut self, pressed: bool, button: MouseButton) {
        let hit = self.view.hit(&self.tree, self.pointer.0, self.pointer.1);
        let index = match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            _ => 3,
        };
        // An open list takes the click: an option, or a click away that closes it.
        if let Some(m) = &self.view.menu {
            if pressed {
                let picked = m
                    .row_at(self.pointer.0, self.pointer.1)
                    .filter(|&i| !m.options[i].1)
                    .map(|i| (m.select, m.options[i].0.clone()));
                let inside = m.rect.contains((self.pointer.0, self.pointer.1));
                if inside && picked.is_none() {
                    return;
                }
                self.close_menu();
                if let Some((select, value)) = picked {
                    self.choose(select, value);
                }
                self.pressed_on = None;
            }
            return;
        }
        let Some(n) = hit else { return };
        let extra = json!({ "button": index });
        if pressed {
            // A drag region moves the window, as `data-tauri-drag-region` does.
            if index == 0
                && self.focus_target(n).is_none()
                && self.chain(Some(n)).iter().any(|&a| {
                    let el = self.tree.get(a);
                    el.attr("data-drag-region").is_some()
                        || el.attr("data-tauri-drag-region").is_some()
                })
                && let Some(w) = &self.window
            {
                let _ = w.drag_window();
                return;
            }
            self.send(n, "mousedown", extra.clone());
            self.send(n, "pointerdown", extra);
            if index == 0 {
                self.pressed_on = Some(n);
                self.view.state.active = self.chain(hit);
                let target = self.focus_target(n);
                // A rich text toolbar button leaves the focus in the editor.
                let command = self
                    .chain(Some(n))
                    .into_iter()
                    .any(|a| self.tree.get(a).attr("data-rx-command").is_some());
                if !command {
                    self.focus(target);
                }
                if let Some(t) = target.filter(|t| !command && self.view.rich.contains_key(t))
                    && let Some(p) = self.view.rich_hit(t, self.pointer.0, self.pointer.1)
                    && let Some(r) = self.view.rich.get_mut(&t)
                {
                    let anchor = if self.modifiers.shift_key() {
                        r.editor.selection.anchor
                    } else {
                        p
                    };
                    r.editor.select(anchor, p);
                    self.selecting = true;
                    self.blink();
                    self.dirty.paint = true;
                }
                self.view.state.focus_visible = false;
                if let Some(t) = target
                    && self.view.edit.as_ref().is_some_and(|e| e.node == t)
                    && let Some(i) =
                        self.view
                            .field_index(&self.tree, t, self.pointer.0, self.pointer.1)
                    && let Some(e) = self.view.edit.as_mut()
                {
                    e.caret = i;
                    if !self.modifiers.shift_key() {
                        e.anchor = i;
                    }
                    self.selecting = true;
                    self.dirty.paint = true;
                }
                if self.view.sheet.stateful {
                    self.dirty.style = true;
                }
                self.redraw();
            } else if index == 2 {
                self.send(n, "contextmenu", json!({ "button": 2 }));
            }
            return;
        }
        self.send(n, "mouseup", extra.clone());
        self.send(n, "pointerup", extra);
        if index != 0 {
            return;
        }
        self.selecting = false;
        let pressed_on = self.pressed_on.take();
        if !self.view.state.active.is_empty() {
            self.view.state.active.clear();
            if self.view.sheet.stateful {
                self.dirty.style = true;
                self.redraw();
            }
        }
        // A click: down and up on the same element, or one inside the other.
        let Some(down) = pressed_on else { return };
        let target = if self.chain(Some(n)).contains(&down) {
            down
        } else if self.chain(Some(down)).contains(&n) {
            n
        } else {
            return;
        };
        if self.chain(Some(target)).iter().any(|&a| {
            matches!(
                self.tree.get(a).tag.as_str(),
                "button" | "input" | "select" | "textarea"
            ) && self.tree.get(a).attr("disabled").is_some()
        }) {
            return;
        }
        self.activate(target);
        self.send(target, "click", json!({ "button": 0 }));
        self.follow_link(target);
        if let Some(b) = self
            .chain(Some(target))
            .into_iter()
            .find(|&a| self.tree.get(a).attr("data-rx-command").is_some())
        {
            self.rich_command(b);
        }
        if let Some(select) = self
            .chain(Some(target))
            .into_iter()
            .find(|&a| self.tree.get(a).tag == "select")
        {
            self.open_menu(select);
        }
        // A submit button submits its form.
        if let Some(b) = self
            .chain(Some(target))
            .into_iter()
            .find(|&a| self.tree.get(a).tag == "button")
            && matches!(self.tree.get(b).attr("type"), None | Some("submit"))
        {
            self.submit(b);
        }
        let now = Instant::now();
        let count = match self.last_click {
            Some((at, node, c))
                if node == target && now.duration_since(at) < Duration::from_millis(450) =>
            {
                c + 1
            }
            _ => 1,
        };
        self.last_click = Some((now, target, count));
        if count == 2 {
            self.send(target, "dblclick", json!({ "button": 0 }));
            // Double click in a field: the word under the pointer.
            if let Some(e) = self.view.edit.clone() {
                let value = self
                    .tree
                    .get(e.node)
                    .attr("value")
                    .unwrap_or("")
                    .to_string();
                let caret = e.caret.min(value.len());
                let start = value[..caret]
                    .rfind(|c: char| !c.is_alphanumeric())
                    .map_or(0, |p| p + 1);
                let end = value[caret..]
                    .find(|c: char| !c.is_alphanumeric())
                    .map_or(value.len(), |p| caret + p);
                self.view.edit = Some(Edit {
                    anchor: start,
                    caret: end,
                    ..e
                });
                self.dirty.paint = true;
            }
        } else if count == 3
            && let Some(e) = self.view.edit.clone()
        {
            // Triple click: the whole value.
            let len = self.tree.get(e.node).attr("value").map_or(0, str::len);
            self.view.edit = Some(Edit {
                anchor: 0,
                caret: len,
                ..e
            });
            self.dirty.paint = true;
        }
    }
}

/// The caret's half period: on for this long, then off.
const BLINK: Duration = Duration::from_millis(530);

/// A frame for the first ones after the window opens: it may not be on
/// screen yet.
const EARLY: Duration = Duration::from_millis(16);

/// When the loop must wake by itself, with nothing else to wake it: the
/// next early frame, or the caret's next blink while a field is edited in a
/// focused window. `None`: only an event, a runtime write or the floor
/// (`FLOOR`) wakes it.
fn next_wake(now: Instant, early: u32, blinking: bool, blink_from: Instant) -> Option<Instant> {
    if early > 0 {
        return Some(now + EARLY);
    }
    if blinking {
        let ms = BLINK.as_millis();
        let gone = now.saturating_duration_since(blink_from).as_millis();
        let next = (gone / ms + 1) * ms;
        return Some(blink_from + Duration::from_millis(next as u64));
    }
    None
}

impl ApplicationHandler for Engine {
    fn new_events(&mut self, event_loop: &dyn ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            self.proxy_wake_up(event_loop);
        }
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        let blinking = self.view.edit.is_some() && self.window_focused;
        event_loop.set_control_flow(
            match next_wake(Instant::now(), self.early, blinking, self.blink_from) {
                Some(at) => ControlFlow::WaitUntil(at),
                None => ControlFlow::Wait,
            },
        );
    }

    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let placement = self
            .placement
            .take()
            .unwrap_or_else(|| placement::Placement::new(&self.config, Default::default()));
        // Made hidden: AccessKit must know the window before it is shown,
        // and it is shown once placed.
        let attributes = placement.attributes(&self.config);
        // The alpha byte reaches the compositor on macOS and Wayland too.
        softbuffer::present_alpha(placement.plan.transparent);
        let window: Arc<dyn Window> = match event_loop.create_window(attributes) {
            Ok(window) => Arc::from(window),
            Err(e) => return fail(event_loop, format!("the window could not be made: {e}")),
        };
        #[cfg(feature = "a11y")]
        {
            self.access = a11y::Access::new(window.as_ref());
        }
        placement::place(window.as_ref(), &placement);
        #[cfg(feature = "gpu")]
        {
            let size = window.surface_size();
            let handle: Arc<dyn anyrender::WindowHandle> = Arc::new(window.clone());
            self.gpu = gpu::Gpu::start(handle, size.width, size.height, self.view.transparent);
        }
        #[cfg(feature = "gpu")]
        let processor = self.gpu.is_none();
        #[cfg(not(feature = "gpu"))]
        let processor = true;
        if processor {
            let context = match softbuffer::Context::new(window.clone()) {
                Ok(context) => context,
                Err(e) => return fail(event_loop, format!("no display to paint on: {e}")),
            };
            match softbuffer::Surface::new(&context, window.clone()) {
                Ok(surface) => self.surface = Some(surface),
                Err(e) => return fail(event_loop, format!("no surface to paint on: {e}")),
            }
        }
        // `prefers-color-scheme` follows the system.
        self.view.dark = window.theme() == Some(winit::window::Theme::Dark);
        self.window = Some(window);
        if let Some(ids) = self.ids.take() {
            rustx_runtime::engine::ready(ids);
        }
        self.frame();
        self.redraw();
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        _id: WindowId,
        event: WindowEvent,
    ) {
        #[cfg(feature = "a11y")]
        if let (Some(access), Some(window)) = (&mut self.access, &self.window) {
            access.window_event(window.as_ref(), &event);
        }
        match event {
            WindowEvent::CloseRequested => {
                if self.remember
                    && let Some(w) = &self.window
                {
                    placement::remember_now(&self.config.title, w.as_ref());
                }
                if rustx_runtime::engine::close_requested() {
                    rustx_runtime::engine::shut_down();
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => self.paint(),
            WindowEvent::SurfaceResized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.dirty.layout = true;
            }
            // X11 without a compositor keeps no copy of the window: shown,
            // uncovered or focused again, it is painted again.
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                self.blink();
                if !focused {
                    self.close_menu();
                }
                self.dirty.paint = true;
            }
            WindowEvent::Occluded(false) => self.dirty.paint = true,
            WindowEvent::ThemeChanged(theme) => {
                self.view.dark = theme == winit::window::Theme::Dark;
                self.dirty.layout = true;
            }
            WindowEvent::Ime(Ime::Preedit(text, _)) if self.rich_focus().is_some() => {
                let node = self.rich_focus().unwrap_or_default();
                self.rich_do(node, |e| e.set_preedit(&text));
            }
            WindowEvent::Ime(Ime::Preedit(text, _)) if text.is_empty() => {}
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::PointerMoved { position, .. } => {
                let scale = self.window.as_ref().map_or(1.0, |w| w.scale_factor()) * self.zoom;
                self.pointer = (position.x / scale, position.y / scale);
                self.pointer_moved();
            }
            WindowEvent::PointerLeft { .. } => {
                self.pointer = (-1.0, -1.0);
                self.pointer_moved();
            }
            WindowEvent::PointerButton {
                state,
                button: ButtonSource::Mouse(b),
                ..
            } => {
                self.button(state == ElementState::Pressed, b);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let d = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        Vec2::new(-x as f64 * 48.0, -y as f64 * 48.0)
                    }
                    MouseScrollDelta::PixelDelta(p) => {
                        Vec2::new(-p.x / self.scale.max(1.0), -p.y / self.scale.max(1.0))
                    }
                    _ => Vec2::ZERO,
                };
                // Shift turns a wheel sideways.
                let d = if self.modifiers.shift_key() && d.x == 0.0 {
                    Vec2::new(d.y, 0.0)
                } else {
                    d
                };
                if let Some(m) = self.view.menu.as_mut() {
                    let max = (m.row * m.options.len() as f64 + 8.0 - m.rect.height()).max(0.0);
                    m.scroll = (m.scroll + d.y).clamp(0.0, max);
                    self.dirty.paint = true;
                } else if let Some(n) = self.view.hit(&self.tree, self.pointer.0, self.pointer.1) {
                    self.send(n, "wheel", json!({ "delta_x": d.x, "delta_y": d.y }));
                    self.scroll(n, d);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let text = event.text.as_ref().map(|t| t.to_string());
                self.key(
                    event.logical_key.clone(),
                    text,
                    event.state == ElementState::Pressed,
                );
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.type_text(&text),
            _ => {}
        }
        if self.dirty.any() {
            self.redraw();
        }
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        let asked = self
            .window
            .as_ref()
            .map(|w| window::drain(w.as_ref()))
            .unwrap_or_default();
        if asked.print {
            self.print();
        }
        if let Some(w) = &self.window
            && asked.close
        {
            if self.remember {
                placement::remember_now(&self.config.title, w.as_ref());
            }
            rustx_runtime::engine::shut_down();
            event_loop.exit();
            return;
        }
        self.frame();
        #[cfg(feature = "a11y")]
        self.reader();
        // The first frames after the window opens: it may not be on screen yet.
        self.early = self.early.saturating_sub(1);
        // The caret blinks, at the usual 530 ms.
        if self.view.edit.is_some() && self.window_focused {
            let on = (self.blink_from.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2);
            if on != self.view.caret_on {
                self.view.caret_on = on;
                self.dirty.paint = true;
            }
        }
        if self.dirty.any() || self.early > 0 {
            self.redraw();
        }
    }
}

thread_local! {
    /// Why the event loop was stopped, when it was stopped by a failure.
    static FAILED: std::cell::RefCell<Option<HostError>> = const { std::cell::RefCell::new(None) };
}

/// Stop the event loop, and have `run` answer with `why` instead of a
/// panic in the middle of winit's callback.
fn fail(event_loop: &dyn ActiveEventLoop, why: String) {
    FAILED.with(|failed| *failed.borrow_mut() = Some(HostError(why)));
    event_loop.exit();
}

fn run(config: Config, hooks: Hooks) -> Result<Infallible, HostError> {
    let html = match &config.document {
        Some(d) => d.clone(),
        None => std::fs::read_to_string(config.root.join(config.entry.trim_start_matches('/')))
            .unwrap_or_else(|_| "<body><div id=\"app\"></div></body>".to_string()),
    };
    let ids = page_ids(&html);
    for sheet in page_sheets(&html, &config.root) {
        add_stylesheet(&sheet);
    }
    window::install();
    if std::env::var_os("RUSTX_HEADLESS").is_some() {
        return headless::run(config, hooks, ids);
    }
    let event_loop = EventLoop::new().map_err(|e| HostError(format!("no event loop: {e}")))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    rustx_runtime::engine::set_waker(move || proxy.wake_up());
    // The floor under work nothing announces, as the other engine has.
    // The caret and the first frames wake the loop at their own deadlines
    // (`next_wake`); runtime writes wake it themselves.
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(rustx_runtime::host::FLOOR);
            rustx_runtime::host::wake();
        }
    });
    let engine = Engine::new(config, hooks, ids);
    event_loop
        .run_app(Box::new(engine))
        .map_err(|e| HostError(format!("the window could not run: {e}")))?;
    if let Some(failed) = FAILED.with(|failed| failed.borrow_mut().take()) {
        return Err(failed);
    }
    std::process::exit(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 200 × 100 pixels of black and white stripes 2 px wide, and over the
    /// middle a card with `card` as its style; the pixels painted.
    fn stripes_under(card: &str) -> Vec<u8> {
        let mut ops = vec![
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["sa", 2, "style", "display:flex;width:200px;height:100px"]),
        ];
        for i in 0..100 {
            let id = 10 + i;
            ops.push(json!(["el", id, "div"]));
            let colour = if i % 2 == 0 { "#000" } else { "#fff" };
            ops.push(json!([
                "sa",
                id,
                "style",
                format!("width:2px;height:100px;background:{colour}")
            ]));
            ops.push(json!(["ap", 2, id]));
        }
        ops.push(json!(["el", 3, "div"]));
        ops.push(json!([
            "sa",
            3,
            "style",
            format!("position:absolute;left:50px;top:25px;width:100px;height:50px;{card}")
        ]));
        ops.push(json!(["ap", 1, 2]));
        ops.push(json!(["ap", 1, 3]));
        let mut tree = Tree::new(&["app".into()]);
        tree.apply(&ops);
        let mut view = View::new();
        view.sheet.add("body{margin:0}");
        view.layout(&tree, (200.0, 100.0));
        let mut pixels = vec![0u8; 200 * 100 * 4];
        let scene = damage::record(200, 100, |s| view.paint(&tree, s, kurbo::Affine::IDENTITY));
        let _ = damage::Painter::new().paint(scene, 200, 100, 0, &mut pixels);
        pixels
    }

    /// How much neighbouring pixels differ along row `y`, from `x0` to `x1`.
    fn contrast(p: &[u8], y: usize, x0: usize, x1: usize) -> u32 {
        (x0..x1)
            .map(|x| {
                let i = (y * 200 + x) * 4;
                (p[i] as i32 - p[i + 4] as i32).unsigned_abs()
            })
            .sum()
    }

    #[test]
    fn a_backdrop_filter_blurs_what_is_behind_the_card_only() {
        let plain = stripes_under("");
        let glass = stripes_under("backdrop-filter:blur(6px)");
        assert!(contrast(&plain, 50, 60, 140) > 5000, "stripes to blur");
        let (inside, outside) = (contrast(&glass, 50, 60, 140), contrast(&glass, 10, 60, 140));
        assert!(inside * 10 < outside, "inside {inside}, outside {outside}");
        assert_eq!(contrast(&glass, 10, 0, 199), contrast(&plain, 10, 0, 199));
        // An unknown function drops the whole list, as a browser does.
        assert_eq!(stripes_under("backdrop-filter:blur(6px) wobble(2)"), plain);
    }

    #[test]
    fn the_loop_wakes_only_for_early_frames_and_the_caret() {
        let t = Instant::now();
        assert_eq!(next_wake(t, 0, false, t), None);
        assert_eq!(next_wake(t, 3, false, t), Some(t + EARLY));
        let from = t - Duration::from_millis(600);
        assert_eq!(
            next_wake(t, 0, true, from),
            Some(from + Duration::from_millis(1060))
        );
        assert_eq!(next_wake(t, 0, true, t), Some(t + BLINK));
    }

    #[test]
    fn the_page_names_where_pages_mount() {
        assert_eq!(
            page_ids("<head><meta id=\"x\"></head><body><div id=\"app\"></div></body>"),
            ["app"]
        );
    }

    #[test]
    fn a_document_names_its_sheets() {
        let dir = std::env::temp_dir().join(format!("rustx-view-sheets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("app.css"), ".a{color:red}").unwrap();
        let sheets = page_sheets(
            "<head><style>.b{x:y}</style><link rel=\"stylesheet\" href=\"/app.css\"></head>",
            &dir,
        );
        assert_eq!(sheets, [".b{x:y}", ".a{color:red}"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_are_named_as_the_dom_names_them() {
        assert_eq!(key_name(&Key::Named(NamedKey::Enter)), "Enter");
        assert_eq!(key_name(&Key::Character(" ".into())), " ");
        assert_eq!(key_name(&Key::Character("a".into())), "a");
    }

    #[test]
    fn a_zoomed_window_lays_the_page_out_in_fewer_css_pixels() {
        let mut engine = Engine::new(
            Config::new("zoom", "."),
            Hooks::default(),
            vec!["app".into()],
        );
        engine.zoom = 2.0;
        engine.render_frame(200, 100, 1.0);
        assert_eq!(engine.view.viewport, (100.0, 50.0));
    }

    #[test]
    fn a_window_turned_on_its_side_is_painted_afresh() {
        // 800×600 and 600×800 are the same number of pixels: a buffer kept
        // by its length was repainted in part, with rows of the old width.
        let page = || {
            let mut engine = Engine::new(
                Config::new("side", "."),
                Hooks::default(),
                vec!["app".into()],
            );
            // A corner box: a row of the wrong width puts it elsewhere.
            engine.tree.apply(&[
                json!(["by", 1, "app"]),
                json!(["el", 2, "div"]),
                json!([
                    "sa",
                    2,
                    "style",
                    "position:absolute;left:0;top:0;width:20px;height:30px;background:#f00"
                ]),
                json!(["ap", 1, 2]),
            ]);
            engine.dirty.style = true;
            engine.dirty.layout = true;
            engine
        };
        let fresh = |w, h| {
            let mut engine = page();
            engine.render_frame(w, h, 1.0);
            engine.pixels
        };
        let mut engine = page();
        engine.render_frame(80, 60, 1.0);
        engine.render_frame(60, 80, 1.0);
        assert_eq!(engine.pixels_size, (60, 80));
        assert!(
            engine.pixels == fresh(60, 80),
            "the turned window matches one opened at that size"
        );
    }

    /// `cargo test --release -p rustx-view --lib -- --ignored --nocapture`:
    /// a list of 10,000 rows in a scroll box, a wheel notch at a time, each
    /// timed from the notch to its painted pixels (place and damage paint).
    #[test]
    #[ignore]
    fn ten_thousand_rows_scroll() {
        let mut ops = vec![
            json!(["by", 1, "app"]),
            json!(["el", 2, "ul"]),
            json!(["sa", 2, "style", "height:600px;overflow:auto;margin:0"]),
        ];
        for i in 0..10_000u64 {
            let (li, tx) = (10 + i * 2, 11 + i * 2);
            ops.push(json!(["el", li, "li"]));
            ops.push(json!(["tx", tx, format!("row {i}: some text in the row")]));
            ops.push(json!(["ap", li, tx]));
            ops.push(json!(["ap", 2, li]));
        }
        ops.push(json!(["ap", 1, 2]));
        let mut tree = Tree::new(&["app".into()]);
        tree.apply(&ops);
        let mut view = View::new();
        view.sheet.add("body{margin:0}");
        let started = Instant::now();
        view.layout(&tree, (800.0, 600.0));
        let laid = started.elapsed();
        let list = tree.of_runtime(2).unwrap();
        let mut painter = damage::Painter::new();
        let mut pixels = vec![0u8; 800 * 600 * 4];
        let mut frame = |view: &View, pixels: &mut Vec<u8>, age: u8| {
            let scene = damage::record(800, 600, |s| view.paint(&tree, s, kurbo::Affine::IDENTITY));
            let _ = painter.paint(scene, 800, 600, age, pixels);
        };
        frame(&view, &mut pixels, 0);
        let mut times = Vec::new();
        let (mut placing, mut painting) = (0.0, 0.0);
        for _ in 0..200 {
            let t = Instant::now();
            view.scroll_by(&tree, list, Vec2::new(0.0, 48.0));
            let placed = t.elapsed().as_secs_f64() * 1000.0;
            frame(&view, &mut pixels, 1);
            let all = t.elapsed().as_secs_f64() * 1000.0;
            placing += placed / 200.0;
            painting += (all - placed) / 200.0;
            times.push(all);
        }
        println!("place {placing:.3} ms, record and paint {painting:.3} ms on average");
        times.sort_by(f64::total_cmp);
        let rss = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmHWM"))
                    .map(str::to_string)
            })
            .unwrap_or_default();
        println!(
            "10000 rows: layout {:.1} ms; scroll notch median {:.3} ms, worst {:.3} ms; {}",
            laid.as_secs_f64() * 1000.0,
            times[times.len() / 2],
            times[times.len() - 1],
            rss
        );
    }
}

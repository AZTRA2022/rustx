//! The window without a window: the same document, runtime, JavaScript and
//! events, driven by a script instead of a person. What makes any rustx
//! application testable on a machine with no display, and in CI.
//!
//! `RUSTX_HEADLESS="click button; expect button 'Clicked 1 times'" cargo run`
//!
//! Steps, separated by `;` or new lines:
//! - `click <selector>`: pointer down and up at the centre of the element;
//! - `type <selector> '<text>'`: focus the field, then type the text;
//! - `key <name>`: a key press on the focused element (`Enter`, `Tab`, `a`);
//! - `expect <selector> '<text>'`: the element's text contains the text;
//! - `absent <selector>`: nothing matches;
//! - `count <selector> <n>`: exactly n elements match;
//! - `go <path>`: navigate to a route (`/settings`);
//! - `frames <n>`: run n frames (timers, animations);
//! - `wait <ms>`: run frames for that long;
//! - `play <ms>`: the same, painting each frame that changed as the
//!   window does: frames painted a second, median and worst cost, on stdout;
//! - `shot <file.png>`: the window's pixels, painted as the window paints;
//! - `bench <n> [selector]`: n frames (clicking the selector), style,
//!   layout and paint each: median and worst time, on stdout;
//! - `monkey <n> [seed]`: n clicks on what a person could click, picked
//!   with a fixed seed (the same run every time);
//! - `print`: the document's text, on stdout;
//! - `rects <selector>`: each match's box (x, y, width, height) and class,
//!   on stdout.
//!
//! Exits 0 when every step passed and nothing failed on the way (a script
//! error, a promise rejected, a command the document refused, a panic), 1
//! otherwise, with what went wrong on stderr.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use blitz_dom::{Document as _, DocumentConfig};
use blitz_html::HtmlDocument;
use blitz_traits::events::{
    BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, BlitzWheelDelta, BlitzWheelEvent, KeyState,
    MouseEventButton, MouseEventButtons, PointerCoords, PointerDetails, UiEvent, UiEventData,
};
use blitz_traits::shell::Viewport;
use keyboard_types::{Code, Key, Location, Modifiers, NamedKey};
use rustx_runtime::host::{Config, Hooks, HostError};

use crate::apply::NativeDoc;

/// Failures seen while the page ran: scripts, promises, refused commands.
static FAILURES: AtomicUsize = AtomicUsize::new(0);

/// Frames run so far, for the watchdog.
static FRAMES: AtomicUsize = AtomicUsize::new(0);

/// Count a failure (and say it), so a headless run can fail on it.
pub(crate) fn failed(what: impl std::fmt::Display) {
    FAILURES.fetch_add(1, Ordering::Relaxed);
    eprintln!("rustx-native: {what}");
}

/// Failures counted so far.
pub fn failures() -> usize {
    FAILURES.load(Ordering::Relaxed)
}

/// One application, in a document with no window.
pub struct Session {
    /// The page, as the window would show it.
    pub doc: NativeDoc,
    on_tick: Box<dyn Fn()>,
    /// The clock of CSS animations and transitions: time since opening.
    started: Instant,
    /// Frames as the window paints them: only what changed.
    painter: crate::damage::Painter,
    whole: Vec<u8>,
}

impl Session {
    /// Load the application's page, mount it, run the first frame.
    pub fn open(config: &Config, hooks: Hooks, size: (u32, u32)) -> Session {
        #[cfg(feature = "js")]
        crate::js::set_app(&config.title);
        let (html, page_scripts) =
            crate::page::load(&config.root, &config.entry, config.document.as_deref());
        let html = HtmlDocument::from_html(
            &html,
            DocumentConfig {
                base_url: Some(crate::net::ORIGIN.to_string()),
                net_provider: Some(Arc::new(crate::net::Files {
                    root: config.root.clone(),
                })),
                ua_stylesheets: crate::ua::sheets(),
                font_ctx: crate::fonts::context(),
                ..Default::default()
            },
        );
        let mut doc = NativeDoc::new(html);
        doc.page_has_scripts = !page_scripts.is_empty()
        // A `contenteditable` in `index.html` is edited by the engine too.
        || blitz_dom::Document::inner(&doc.html).query_selector("[contenteditable]").ok().flatten().is_some();
        doc.scripts = config.scripts.iter().cloned().chain(page_scripts).collect();
        doc.root = config.root.clone();
        // Light, unless `RUSTX_THEME=dark` asks otherwise: a run does not
        // depend on the desktop it happens on.
        let dark = std::env::var("RUSTX_THEME").is_ok_and(|t| t.eq_ignore_ascii_case("dark"));
        doc.inner_mut().set_viewport(Viewport {
            window_size: size,
            color_scheme: if dark {
                blitz_traits::shell::ColorScheme::Dark
            } else {
                blitz_traits::shell::ColorScheme::Light
            },
            ..Default::default()
        });
        // Painted as the window would be: see-through, tinted, rounded.
        let plan = rustx_runtime::window::planned();
        crate::damage::see_through(plan.transparent, crate::host::surface_of(&plan));
        crate::window::install();
        #[cfg(feature = "js")]
        crate::js::install();
        rustx_runtime::engine::set_waker(|| {});
        let ids = doc.element_ids();
        rustx_runtime::engine::ready(ids);
        let mut session = Session {
            doc,
            on_tick: hooks.on_tick,
            started: Instant::now(),
            painter: crate::damage::Painter::new(),
            whole: Vec::new(),
        };
        session.frames(2);
        session
    }

    /// One frame: the runtime, its commands, the page's JavaScript, layout.
    /// Returns whether the document changed.
    pub fn frame(&mut self) -> bool {
        FRAMES.fetch_add(1, Ordering::Relaxed);
        let tick = &self.on_tick;
        let changed = crate::host::frame_with(&mut self.doc, &|| tick());
        let now = blitz_traits::time::Timestamp::from_duration(self.started.elapsed());
        self.doc.inner_mut().resolve_frame(now);
        self.doc.deliver_animation_events();
        changed
    }

    /// Run `n` frames, one after the other, with no wait between them.
    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// Run frames for `ms` of wall time, 16 ms apart.
    pub fn wait(&mut self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            self.frame();
            std::thread::sleep(Duration::from_millis(16));
        }
        self.frame();
    }

    /// Run for `ms` of wall time as the window does: a frame every 16 ms,
    /// painted (only what changed) when the document changed. How many
    /// frames reached the screen a second, and what one cost.
    pub fn play(&mut self, ms: u64) -> String {
        let started = Instant::now();
        let until = started + Duration::from_millis(ms);
        let mut next = started;
        let (mut times, mut paints) = (Vec::new(), Vec::new());
        while Instant::now() < until {
            let start = Instant::now();
            if self.frame() {
                let paint = Instant::now();
                self.paint_changed();
                paints.push(paint.elapsed().as_secs_f64() * 1000.0);
                times.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            next += Duration::from_millis(16);
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }
        let seconds = started.elapsed().as_secs_f64();
        let n = times.len();
        if n == 0 {
            return format!("nothing changed in {seconds:.1} s");
        }
        let worst = times.iter().copied().fold(0.0, f64::max);
        let median = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let (all, paint) = (median(&mut times), median(&mut paints));
        format!(
            "{n} frames painted in {seconds:.1} s ({:.1} a second): median {all:.2} ms (frame, style and layout {:.2} ms; paint {paint:.2} ms), worst {worst:.2} ms",
            n as f64 / seconds,
            all - paint
        )
    }

    fn node(&self, selector: &str) -> Result<blitz_dom::NodeId, String> {
        self.doc
            .inner()
            .query_selector(selector)
            .map_err(|_| format!("`{selector}` is not a selector"))?
            .ok_or_else(|| format!("nothing matches `{selector}`"))
    }

    /// The text of the first element `selector` matches.
    pub fn text(&self, selector: &str) -> Result<String, String> {
        let node = self.node(selector)?;
        Ok(self
            .doc
            .inner()
            .get_node(node)
            .map(|n| n.text_content())
            .unwrap_or_default())
    }

    fn pointer(&mut self, x: f32, y: f32, down: Option<bool>) {
        // `x`, `y` are in the window; the page is where they land once the
        // viewport's scroll is added, as the window's shell computes it. A
        // click below the fold missed its element while they were equal.
        let scroll = self.doc.inner().viewport_scroll();
        let event = BlitzPointerEvent {
            id: BlitzPointerId::MOUSE,
            is_primary: true,
            coords: PointerCoords {
                page_x: x + scroll.x as f32,
                page_y: y + scroll.y as f32,
                screen_x: x,
                screen_y: y,
                client_x: x,
                client_y: y,
            },
            button: MouseEventButton::Main,
            buttons: if down == Some(true) {
                MouseEventButtons::Primary
            } else {
                MouseEventButtons::None
            },
            mods: Modifiers::empty(),
            details: PointerDetails::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        };
        let data = match down {
            None => UiEventData::PointerMove(event),
            Some(true) => UiEventData::PointerDown(event),
            Some(false) => UiEventData::PointerUp(event),
        };
        self.doc.handle_ui_event(UiEvent::untimed(data));
    }

    /// Move to the centre of the element, press, release: what a person does.
    pub fn click(&mut self, selector: &str) -> Result<(), String> {
        self.frame();
        let node = self.node(selector)?;
        // As a person would: brought into view first, in whatever scrolls it.
        self.doc.inner_mut().scroll_into_view(
            node,
            blitz_dom::ScrollBehavior::Instant,
            blitz_dom::ScrollLogicalPosition::Nearest,
            blitz_dom::ScrollLogicalPosition::Nearest,
        );
        self.frame();
        let rect =
            boxed(&self.doc.inner(), node).ok_or_else(|| format!("`{selector}` has no box"))?;
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return Err(format!(
                "`{selector}` is not visible ({} x {})",
                rect.width, rect.height
            ));
        }
        let (x, y) = (
            (rect.x + rect.width / 2.0) as f32,
            (rect.y + rect.height / 2.0) as f32,
        );
        self.pointer(x, y, None);
        self.pointer(x, y, Some(true));
        self.pointer(x, y, Some(false));
        self.frames(2);
        Ok(())
    }

    /// Press and release a key on the focused element: `Enter`, `a`,
    /// `Ctrl+k`, `Shift+Tab`.
    pub fn key(&mut self, name: &str) {
        // `Ctrl+k`, `Shift+Tab`, `Ctrl+Shift+p`: the modifiers held during the key.
        let mut modifiers = Modifiers::empty();
        let mut name = name;
        while let Some((held, rest)) = name.split_once('+').filter(|(_, rest)| !rest.is_empty()) {
            let one = match held {
                "Ctrl" | "Control" => Modifiers::CONTROL,
                "Shift" => Modifiers::SHIFT,
                "Alt" => Modifiers::ALT,
                "Meta" | "Super" => Modifiers::META,
                _ => break,
            };
            modifiers |= one;
            name = rest;
        }
        let key = match name {
            "Enter" => Key::Named(NamedKey::Enter),
            "Tab" => Key::Named(NamedKey::Tab),
            "Escape" => Key::Named(NamedKey::Escape),
            "Backspace" => Key::Named(NamedKey::Backspace),
            "ArrowUp" => Key::Named(NamedKey::ArrowUp),
            "ArrowDown" => Key::Named(NamedKey::ArrowDown),
            "ArrowLeft" => Key::Named(NamedKey::ArrowLeft),
            "ArrowRight" => Key::Named(NamedKey::ArrowRight),
            "Space" | " " => Key::Character(" ".into()),
            other => Key::Character(other.into()),
        };
        let text = match &key {
            Key::Character(c) => Some(blitz_traits::SmolStr::new(c)),
            Key::Named(NamedKey::Enter) => Some(blitz_traits::SmolStr::new("\r")),
            _ => None,
        };
        for state in [KeyState::Pressed, KeyState::Released] {
            let event = BlitzKeyEvent {
                key: key.clone(),
                code: Code::Unidentified,
                modifiers,
                location: Location::Standard,
                is_auto_repeating: false,
                is_composing: false,
                state,
                text: if state == KeyState::Pressed {
                    text.clone()
                } else {
                    None
                },
            };
            let data = if state == KeyState::Pressed {
                UiEventData::KeyDown(event)
            } else {
                UiEventData::KeyUp(event)
            };
            self.doc.handle_ui_event(UiEvent::untimed(data));
        }
        self.frame();
    }

    /// Click the field, then type each character.
    pub fn type_text(&mut self, selector: &str, text: &str) -> Result<(), String> {
        self.click(selector)?;
        for c in text.chars() {
            self.key(&c.to_string());
        }
        self.frames(2);
        Ok(())
    }

    /// The window's pixels (RGBA, `size` of the viewport), painted by the
    /// same Vello CPU renderer the window uses.
    pub fn paint(&mut self) -> (u32, u32, Vec<u8>) {
        use anyrender::ImageRenderer;
        let (w, h) = self.doc.inner().viewport().window_size;
        let scale = self.doc.inner().viewport().scale_f64();
        self.doc.inner_mut().resolve_at_frame_time();
        let mut inner = self.doc.inner_mut();
        // Recorded as the window's frame is, so what is done on the
        // recording (`backdrop-filter`) is in the picture too.
        let scene = crate::damage::record(w, h, |p| {
            blitz_paint::paint_scene(p, &mut inner, scale, w, h, 0, 0);
        });
        drop(inner);
        let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(w, h);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        renderer.render(|p| scene.replay(p, kurbo::Affine::IDENTITY), &mut pixels);
        (w, h, pixels)
    }

    /// Paint as the window does: what changed since the last frame (its
    /// buffer keeps the rest). Returns the share of the window painted.
    pub fn paint_changed(&mut self) -> f64 {
        let (w, h) = self.doc.inner().viewport().window_size;
        let scale = self.doc.inner().viewport().scale_f64();
        self.doc.inner_mut().resolve_at_frame_time();
        let mut inner = self.doc.inner_mut();
        let scene = crate::damage::record(w, h, |p| {
            blitz_paint::paint_scene(p, &mut inner, scale, w, h, 0, 0);
        });
        drop(inner);
        self.whole.resize((w * h * 4) as usize, 0);
        self.painter
            .paint(scene, w, h, 1, &mut self.whole)
            .share(w, h)
    }

    /// The window as a PNG file.
    pub fn screenshot(&mut self, path: &str) -> Result<(), String> {
        let (w, h, pixels) = self.paint();
        let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&pixels).map_err(|e| e.to_string())
    }

    /// `n` frames that each change the document (a click on `selector` when
    /// given), restyle, lay out and paint: the time of one, median and worst.
    pub fn bench(&mut self, n: usize, selector: Option<&str>) -> Result<String, String> {
        let mut times = Vec::with_capacity(n);
        let mut styles = Vec::with_capacity(n);
        for _ in 0..n {
            let start = Instant::now();
            if let Some(selector) = selector {
                self.click(selector)?;
            } else {
                self.frame();
            }
            let resolve = Instant::now();
            self.doc.inner_mut().resolve_at_frame_time();
            styles.push((resolve.elapsed() + (resolve - start)).as_secs_f64() * 1000.0);
            self.paint_changed();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let median = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let worst = times.iter().copied().fold(0.0, f64::max);
        let style = median(&mut styles);
        let all = median(&mut times);
        Ok(format!(
            "{n} frames: median {all:.2} ms (script, style and layout {style:.2} ms; paint {:.2} ms), worst {worst:.2} ms",
            all - style
        ))
    }

    /// What a person could click: controls, links, ARIA widgets, and every
    /// element with a click listener of the page's.
    fn clickables(&self) -> Vec<blitz_dom::NodeId> {
        const SELECTOR: &str = "button, a, summary, label, select, input[type=checkbox], input[type=radio], input[type=submit], [role=button], [role=tab], [role=menuitem], [role=checkbox], [role=switch], [role=option], [tabindex]";
        let inner = self.doc.inner();
        let mut out: Vec<blitz_dom::NodeId> = inner
            .query_selector_all(SELECTOR)
            .map(|v| v.into_iter().collect())
            .unwrap_or_default();
        for (id, kind) in &self.doc.listening {
            if matches!(
                kind.as_str(),
                "click" | "pointerdown" | "mousedown" | "pointerup"
            ) && let Some(node) = self.doc.ids.get(id)
            {
                out.push(*node);
            }
        }
        out.sort();
        out.dedup();
        out.retain(|n| {
            inner
                .get_client_bounding_rect(*n)
                .is_some_and(|r| r.width > 0.0 && r.height > 0.0)
        });
        out
    }

    /// `n` clicks on what a person could click, picked with a fixed seed so a
    /// failure happens again on the next run. Stops at the first failure,
    /// naming the element.
    pub fn monkey(&mut self, n: usize, seed: u64) -> Result<(), String> {
        let mut state = seed.max(1);
        for round in 0..n {
            self.frame();
            let targets = self.clickables();
            if targets.is_empty() {
                return Ok(());
            }
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let node = targets[(state % targets.len() as u64) as usize];
            let what = self.describe(node);
            let before = failures();
            let rect = self
                .doc
                .inner()
                .get_client_bounding_rect(node)
                .ok_or("no box")?;
            let (x, y) = (
                (rect.x + rect.width / 2.0) as f32,
                (rect.y + rect.height / 2.0) as f32,
            );
            self.pointer(x, y, None);
            self.pointer(x, y, Some(true));
            self.pointer(x, y, Some(false));
            self.frames(2);
            if failures() > before {
                return Err(format!(
                    "click {} of {n} on {what} failed (above)",
                    round + 1
                ));
            }
        }
        Ok(())
    }

    /// `<button#id.class> "text"`, to say which element it was.
    fn describe(&self, node: blitz_dom::NodeId) -> String {
        let inner = self.doc.inner();
        let Some(n) = inner.get_node(node) else {
            return "?".into();
        };
        let Some(e) = n.element_data() else {
            return "?".into();
        };
        let mut out = format!("<{}", e.name.local);
        if let Some(id) = e.attr(blitz_dom::local_name!("id")) {
            out.push_str(&format!("#{id}"));
        }
        if let Some(class) = e.attr(blitz_dom::local_name!("class")) {
            for c in class.split_whitespace().take(3) {
                out.push_str(&format!(".{c}"));
            }
        }
        let text: String = n
            .text_content()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(40)
            .collect();
        format!("{out}> {text:?}")
    }

    /// Run one step of a script.
    pub fn step(&mut self, step: &str) -> Result<(), String> {
        let (verb, rest) = step.split_once(char::is_whitespace).unwrap_or((step, ""));
        let rest = rest.trim();
        // `<selector> '<text>'`: the text is the last quoted part.
        let quoted = || -> Result<(&str, &str), String> {
            // The first quote outside `[…]`: a selector such as
            // `input[placeholder='Name']` has quotes of its own.
            let open =
                text_quote(rest).ok_or_else(|| format!("`{step}`: the text goes between ' '"))?;
            let text = rest[open + 1..]
                .strip_suffix('\'')
                .ok_or_else(|| format!("`{step}`: the text is not closed"))?;
            Ok((rest[..open].trim(), text))
        };
        match verb {
            "click" => self.click(rest),
            // A probe: an expression evaluated in the page, printed as `js warn: = …`.
            // Steps split at `;`: write statements with the comma operator.
            "js" => {
                #[cfg(feature = "js")]
                {
                    let code = serde_json::to_string(rest).unwrap_or_default();
                    // The same evaluation as `RUSTX_PROBE_DIR` (js.rs).
                    crate::js::queue(format!(
                        "try {{ console.warn('= ' + String((0, eval)({code}))) }} catch (e) {{ console.warn('= threw ' + e) }}"
                    ));
                    self.frames(2);
                    Ok(())
                }
                #[cfg(not(feature = "js"))]
                Err("built without JavaScript".to_string())
            }
            // Blitz's nodes: all it holds, and those in the document; what
            // the page let go of and Blitz still holds is the difference.
            "nodes" => {
                let inner = self.doc.inner();
                let all = inner.tree().len();
                let live = inner
                    .tree()
                    .iter()
                    .filter(|(_, n)| n.flags.is_in_document())
                    .count();
                println!("nodes: {all} held, {live} in the document");
                Ok(())
            }
            // The pointer moved to a point, nothing pressed: hover.
            "move" => {
                let mut xy = rest.split_whitespace().map(str::parse::<f32>);
                match (xy.next(), xy.next()) {
                    (Some(Ok(x)), Some(Ok(y))) => {
                        self.pointer(x, y, None);
                        self.frames(1);
                        self.paint_changed();
                        Ok(())
                    }
                    _ => Err("move <x> <y>".into()),
                }
            }
            // A press at a point of the window, on whatever is there (or nothing).
            "tap" => {
                let mut xy = rest.split_whitespace().map(str::parse::<f32>);
                match (xy.next(), xy.next()) {
                    (Some(Ok(x)), Some(Ok(y))) => {
                        self.pointer(x, y, None);
                        self.pointer(x, y, Some(true));
                        self.pointer(x, y, Some(false));
                        self.frames(2);
                        Ok(())
                    }
                    _ => Err("tap <x> <y>".into()),
                }
            }
            "type" => {
                let (selector, text) = quoted()?;
                self.type_text(selector, text)
            }
            "key" => {
                self.key(rest);
                Ok(())
            }
            "expect" => {
                let (selector, wanted) = quoted()?;
                let got = self.text(selector)?;
                if got.contains(wanted) {
                    Ok(())
                } else {
                    Err(format!("`{selector}` reads {got:?}, not {wanted:?}"))
                }
            }
            "absent" => match self.node(rest) {
                Ok(_) => Err(format!("`{rest}` is there")),
                Err(_) => Ok(()),
            },
            "frames" => {
                self.frames(
                    rest.parse()
                        .map_err(|_| format!("`{step}`: a number of frames"))?,
                );
                Ok(())
            }
            "wait" => {
                self.wait(
                    rest.parse()
                        .map_err(|_| format!("`{step}`: a number of ms"))?,
                );
                Ok(())
            }
            "play" => {
                let report = self.play(
                    rest.parse()
                        .map_err(|_| format!("`{step}`: a number of ms"))?,
                );
                println!("play: {report}");
                Ok(())
            }
            "go" => {
                rustx_runtime::router::navigate(rest);
                self.frames(3);
                Ok(())
            }
            "rects" => {
                let doc = self.doc.inner();
                let found = doc
                    .query_selector_all(rest.trim())
                    .map_err(|_| format!("`{rest}` is not a selector"))?;
                for id in found {
                    let Some(node) = doc.get_node(id) else {
                        continue;
                    };
                    let r = doc.get_client_bounding_rect(id);
                    let class = node
                        .element_data()
                        .and_then(|e| e.attr(blitz_dom::local_name!("class")))
                        .unwrap_or("");
                    let name = node
                        .element_data()
                        .map(|e| e.name.local.to_string())
                        .unwrap_or_default();
                    match r {
                        Some(r) => println!(
                            "rect <{name} class=\"{class:.120}\"> {:.0},{:.0} {:.0}x{:.0}",
                            r.x, r.y, r.width, r.height
                        ),
                        None => println!("rect <{name} class=\"{class:.120}\"> not laid out"),
                    }
                    // What decides a size that looks wrong: the inline
                    // style and the animation Stylo resolved.
                    let inline = node
                        .element_data()
                        .and_then(|e| e.attr(blitz_dom::local_name!("style")))
                        .unwrap_or("");
                    if !inline.is_empty() {
                        println!("     style=\"{inline:.200}\"");
                    }
                    let animation = doc.resolved_style_value(id, "animation-name");
                    if !animation.is_empty() && animation != "none" {
                        println!(
                            "     animation-name: {animation}, height: {}",
                            doc.resolved_style_value(id, "height")
                        );
                    }
                }
                Ok(())
            }
            "count" => {
                let (selector, n) = rest
                    .rsplit_once(char::is_whitespace)
                    .ok_or_else(|| format!("`{step}`: count <selector> <n>"))?;
                let wanted: usize = n.parse().map_err(|_| format!("`{step}`: a number"))?;
                let got = self
                    .doc
                    .inner()
                    .query_selector_all(selector.trim())
                    .map_err(|_| format!("`{selector}` is not a selector"))?
                    .len();
                if got == wanted {
                    Ok(())
                } else {
                    Err(format!("{got} elements match `{selector}`, not {wanted}"))
                }
            }
            "shot" => self.screenshot(rest),
            "monkey" => {
                let mut parts = rest.split_whitespace();
                let n = parts
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(|| format!("`{step}`: monkey <n> [seed]"))?;
                let seed = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0x5eed);
                self.monkey(n, seed)
            }
            "bench" => {
                let (n, selector) = rest
                    .split_once(char::is_whitespace)
                    .map(|(n, s)| (n, Some(s.trim())))
                    .unwrap_or((rest, None));
                let report = self.bench(
                    n.parse()
                        .map_err(|_| format!("`{step}`: bench <n> [selector]"))?,
                    selector,
                )?;
                println!("bench: {report}");
                Ok(())
            }
            // `scroll <n> [dy]`: n wheel notches of dy px (default 40) at the
            // middle of the window, each followed by a frame, timed as `bench`.
            "scroll" => {
                let mut parts = rest.split_whitespace();
                let n: usize = parts
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(|| format!("`{step}`: scroll <n> [dy]"))?;
                let dy: f64 = parts.next().and_then(|d| d.parse().ok()).unwrap_or(40.0);
                let (w, h) = self.doc.inner().viewport().window_size;
                let (x, y) = (w as f32 / 2.0, h as f32 / 2.0);
                let mut times = Vec::with_capacity(n);
                for _ in 0..n {
                    let start = Instant::now();
                    self.doc
                        .handle_ui_event(UiEvent::untimed(UiEventData::Wheel(BlitzWheelEvent {
                            delta: BlitzWheelDelta::Pixels(0.0, -dy),
                            phase: Default::default(),
                            source: Default::default(),
                            coords: PointerCoords {
                                page_x: x,
                                page_y: y,
                                screen_x: x,
                                screen_y: y,
                                client_x: x,
                                client_y: y,
                            },
                            buttons: MouseEventButtons::None,
                            mods: Modifiers::empty(),
                            element: Default::default(),
                        })));
                    self.frame();
                    self.doc.inner_mut().resolve_at_frame_time();
                    self.paint_changed();
                    times.push(start.elapsed().as_secs_f64() * 1000.0);
                }
                let worst = times.iter().copied().fold(0.0, f64::max);
                times.sort_by(f64::total_cmp);
                println!(
                    "scroll: {n} notches: median {:.2} ms, worst {worst:.2} ms",
                    times[n / 2]
                );
                Ok(())
            }
            "print" => {
                println!("{}", self.text("body")?);
                Ok(())
            }
            "" => Ok(()),
            other => Err(format!(
                "`{other}` is not a step (click, type, key, expect, absent, count, go, frames, wait, shot, bench, monkey, print)"
            )),
        }
    }

    /// Every step, stopping at the first that fails. Then the failures the
    /// page had on the way count too.
    pub fn run_script(&mut self, script: &str) -> Result<(), String> {
        // Failures while the page opened count as much as later ones.
        let before = 0;
        for step in script
            .split([';', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let failures_before = failures();
            self.step(step).map_err(|e| format!("{step}: {e}"))?;
            if failures() > failures_before {
                return Err(format!("{step}: the page failed (above)"));
            }
        }
        if failures() > before {
            return Err("the page failed (above)".into());
        }
        Ok(())
    }
}

/// Files a headless run writes go to a folder of its own: the working
/// directory and the XDG data, config and state homes. A test that clicks
/// "export" or "save" must not write into the project or into the data the
/// application keeps for the person whose machine it is.
pub(crate) fn sandbox() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(sandbox_now);
}

fn sandbox_now() {
    let dir = std::env::temp_dir().join(format!("rustx-headless-{}", std::process::id()));
    for sub in ["data", "config", "state"] {
        let _ = std::fs::create_dir_all(dir.join(sub));
    }
    // SAFETY: called from `install`, at start-up, before the program starts
    // threads of its own.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
        std::env::set_var("XDG_STATE_HOME", dir.join("state"));
    }
    let _ = std::env::set_current_dir(&dir);
    eprintln!("rustx-native headless: files go to {}", dir.display());
}

/// The runner `RUSTX_HEADLESS` puts in place of the window.
pub(crate) fn run(config: Config, hooks: Hooks) -> Result<Infallible, HostError> {
    // A process started by a headless run (a second window, a relaunch: this
    // program again, with the same environment) does nothing: otherwise it
    // runs the same script, starts its own, and so on.
    if std::env::var_os("RUSTX_HEADLESS_PARENT").is_some() {
        eprintln!("rustx-native headless: started by a headless run, so not running");
        std::process::exit(0);
    }
    // SAFETY: set before this run starts a thread of its own; the variable is
    // only read at the start of a child process.
    unsafe { std::env::set_var("RUSTX_HEADLESS_PARENT", std::process::id().to_string()) };
    let script = std::env::var("RUSTX_HEADLESS").unwrap_or_default();
    // No frame for a minute: something waits for a person (a dialog, a
    // prompt, a lock), and a test must say so instead of hanging.
    let quiet: u64 = std::env::var("RUSTX_HEADLESS_TIMEOUT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    std::thread::spawn(move || {
        let mut last = FRAMES.load(Ordering::Relaxed);
        loop {
            std::thread::sleep(Duration::from_secs(quiet));
            let now = FRAMES.load(Ordering::Relaxed);
            if now == last {
                eprintln!(
                    "rustx-native headless: FAILED: no frame for {quiet} s: the page waits for something (a dialog, a lock, a loop)"
                );
                std::process::exit(1);
            }
            last = now;
        }
    });
    // A panic in a handler is a failure of the run, even if something catches it.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        FAILURES.fetch_add(1, Ordering::Relaxed);
        previous(info);
    }));
    // `RUSTX_HEADLESS_SIZE=1920x1080`: the window's size in pixels.
    let (w, h) = std::env::var("RUSTX_HEADLESS_SIZE")
        .ok()
        .and_then(|s| {
            s.split_once('x')
                .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        })
        .unwrap_or((config.size.0.max(1), config.size.1.max(1)));
    let mut session = Session::open(&config, hooks, (w, h));
    match session.run_script(&script) {
        Ok(()) => {
            eprintln!("rustx-native headless: ok");
            rustx_runtime::engine::shut_down();
            std::process::exit(0)
        }
        Err(why) => {
            eprintln!("rustx-native headless: FAILED: {why}");
            eprintln!(
                "--- the page's text:\n{}",
                session.text("body").unwrap_or_default()
            );
            std::process::exit(1)
        }
    }
}

/// The element's box, or, when it has none of its own (a `<tr>`: Blitz lays
/// out its cells, not the row), the box around its children's.
fn boxed(
    doc: &blitz_dom::BaseDocument,
    node: blitz_dom::NodeId,
) -> Option<blitz_dom::BoundingRect> {
    let own = doc.get_client_bounding_rect(node)?;
    if own.width > 0.0 && own.height > 0.0 {
        return Some(own);
    }
    let children = doc.get_node(node)?.children.clone();
    let mut around: Option<blitz_dom::BoundingRect> = None;
    for child in children.into_iter().filter_map(|c| boxed(doc, c)) {
        if child.width <= 0.0 || child.height <= 0.0 {
            continue;
        }
        around = Some(match around {
            None => child,
            Some(a) => {
                let (x, y) = (a.x.min(child.x), a.y.min(child.y));
                let right = (a.x + a.width).max(child.x + child.width);
                let bottom = (a.y + a.height).max(child.y + child.height);
                blitz_dom::BoundingRect {
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                }
            }
        });
    }
    around.or(Some(own))
}

/// Where the text of `<selector> '<text>'` opens: the first `'` that is not
/// inside an attribute selector's brackets.
fn text_quote(rest: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut inner_quote = false;
    for (at, c) in rest.char_indices() {
        match c {
            '\'' if depth > 0 => inner_quote = !inner_quote,
            '\'' => return Some(at),
            '[' if !inner_quote => depth += 1,
            ']' if !inner_quote => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod quote_tests {
    use super::text_quote;

    #[test]
    fn the_text_opens_at_the_first_quote_outside_brackets() {
        let rest = "input[placeholder='a name'] 'hello'";
        assert_eq!(&rest[text_quote(rest).unwrap()..], "'hello'");
        assert_eq!(text_quote("#out 'x'"), Some(5));
        assert_eq!(text_quote("#out"), None);
    }
}

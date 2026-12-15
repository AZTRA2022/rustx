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
//! - `frames <n>`: run n frames (timers, animations);
//! - `wait <ms>`: run frames for that long;
//! - `print`: the document's text, on stdout.
//!
//! Exits 0 when every step passed and nothing failed on the way (a script
//! error, a promise rejected, a command the document refused, a panic), 1
//! otherwise, with what went wrong on stderr.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use blitz_dom::{Document as _, DocumentConfig, UserAgentStylesheet};
use blitz_html::HtmlDocument;
use blitz_traits::events::{
    BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, KeyState, MouseEventButton, MouseEventButtons, PointerCoords,
    PointerDetails, UiEvent, UiEventData,
};
use blitz_traits::shell::Viewport;
use keyboard_types::{Code, Key, Location, Modifiers, NamedKey};
use rustx_webview::host::{Config, Hooks, HostError};

use crate::apply::NativeDoc;

/// Failures seen while the page ran: scripts, promises, refused commands.
static FAILURES: AtomicUsize = AtomicUsize::new(0);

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
    pub doc: NativeDoc,
    on_tick: Box<dyn Fn()>,
}

impl Session {
    /// Load the application's page, mount it, run the first frame.
    pub fn open(config: &Config, hooks: Hooks, size: (u32, u32)) -> Session {
        let (html, page_scripts) = crate::page::load(&config.root, &config.entry, config.document.as_deref());
        let html = HtmlDocument::from_html(
            &html,
            DocumentConfig {
                base_url: Some(crate::net::ORIGIN.to_string()),
                net_provider: Some(Arc::new(crate::net::Files { root: config.root.clone() })),
                ua_stylesheets: vec![UserAgentStylesheet::default_sheet()],
                font_ctx: crate::fonts::context(),
                ..Default::default()
            },
        );
        let mut doc = NativeDoc::new(html);
        doc.scripts = config.scripts.iter().cloned().chain(page_scripts).collect();
        doc.root = config.root.clone();
        doc.inner_mut().set_viewport(Viewport { window_size: size, ..Default::default() });
        crate::window::install();
        #[cfg(feature = "js")]
        crate::js::install();
        rustx_webview::engine::set_waker(|| {});
        let ids = doc.element_ids();
        rustx_webview::engine::ready(ids);
        let mut session = Session { doc, on_tick: hooks.on_tick };
        session.frames(2);
        session
    }

    /// One frame: the runtime, its commands, the page's JavaScript, layout.
    pub fn frame(&mut self) {
        let tick = &self.on_tick;
        crate::host::frame_with(&mut self.doc, &|| tick());
        self.doc.inner_mut().resolve_frame(blitz_traits::time::Timestamp::ZERO);
    }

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
        Ok(self.doc.inner().get_node(node).map(|n| n.text_content()).unwrap_or_default())
    }

    fn pointer(&mut self, x: f32, y: f32, down: Option<bool>) {
        let event = BlitzPointerEvent {
            id: BlitzPointerId::MOUSE,
            is_primary: true,
            coords: PointerCoords { page_x: x, page_y: y, screen_x: x, screen_y: y, client_x: x, client_y: y },
            button: MouseEventButton::Main,
            buttons: if down == Some(true) { MouseEventButtons::Primary } else { MouseEventButtons::None },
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
        let rect = self
            .doc
            .inner()
            .get_client_bounding_rect(node)
            .ok_or_else(|| format!("`{selector}` has no box"))?;
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return Err(format!("`{selector}` is not visible ({} x {})", rect.width, rect.height));
        }
        let (x, y) = ((rect.x + rect.width / 2.0) as f32, (rect.y + rect.height / 2.0) as f32);
        self.pointer(x, y, None);
        self.pointer(x, y, Some(true));
        self.pointer(x, y, Some(false));
        self.frames(2);
        Ok(())
    }

    pub fn key(&mut self, name: &str) {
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
                modifiers: Modifiers::empty(),
                location: Location::Standard,
                is_auto_repeating: false,
                is_composing: false,
                state,
                text: if state == KeyState::Pressed { text.clone() } else { None },
            };
            let data = if state == KeyState::Pressed { UiEventData::KeyDown(event) } else { UiEventData::KeyUp(event) };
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

    /// Run one step of a script.
    pub fn step(&mut self, step: &str) -> Result<(), String> {
        let (verb, rest) = step.split_once(char::is_whitespace).unwrap_or((step, ""));
        let rest = rest.trim();
        // `<selector> '<text>'`: the text is the last quoted part.
        let quoted = || -> Result<(&str, &str), String> {
            let open = rest.find('\'').ok_or_else(|| format!("`{step}`: the text goes between ' '"))?;
            let text = rest[open + 1..].strip_suffix('\'').ok_or_else(|| format!("`{step}`: the text is not closed"))?;
            Ok((rest[..open].trim(), text))
        };
        match verb {
            "click" => self.click(rest),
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
                if got.contains(wanted) { Ok(()) } else { Err(format!("`{selector}` reads {got:?}, not {wanted:?}")) }
            }
            "absent" => match self.node(rest) {
                Ok(_) => Err(format!("`{rest}` is there")),
                Err(_) => Ok(()),
            },
            "frames" => {
                self.frames(rest.parse().map_err(|_| format!("`{step}`: a number of frames"))?);
                Ok(())
            }
            "wait" => {
                self.wait(rest.parse().map_err(|_| format!("`{step}`: a number of ms"))?);
                Ok(())
            }
            "print" => {
                println!("{}", self.text("body")?);
                Ok(())
            }
            "" => Ok(()),
            other => Err(format!("`{other}` is not a step (click, type, key, expect, absent, frames, wait, print)")),
        }
    }

    /// Every step, stopping at the first that fails. Then the failures the
    /// page had on the way count too.
    pub fn run_script(&mut self, script: &str) -> Result<(), String> {
        let before = failures();
        for step in script.split([';', '\n']).map(str::trim).filter(|s| !s.is_empty()) {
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

/// The runner `RUSTX_HEADLESS` puts in place of the window.
pub(crate) fn run(config: Config, hooks: Hooks) -> Result<Infallible, HostError> {
    let script = std::env::var("RUSTX_HEADLESS").unwrap_or_default();
    // A panic in a handler is a failure of the run, even if something catches it.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        FAILURES.fetch_add(1, Ordering::Relaxed);
        previous(info);
    }));
    let (w, h) = (config.size.0.max(1), config.size.1.max(1));
    let mut session = Session::open(&config, hooks, (w, h));
    match session.run_script(&script) {
        Ok(()) => {
            eprintln!("rustx-native headless: ok");
            rustx_webview::engine::shut_down();
            std::process::exit(0)
        }
        Err(why) => {
            eprintln!("rustx-native headless: FAILED: {why}");
            eprintln!("--- the page's text:\n{}", session.text("body").unwrap_or_default());
            std::process::exit(1)
        }
    }
}

//! The window without a window, on rustx's own engine: the same tree,
//! runtime and events as the window, driven by a script. The steps are
//! rustx-native's (`crates/rustx-native/src/headless.rs`), so one script
//! tests an application on both engines.
//!
//! `RUSTX_HEADLESS="click button; expect button 'Clicked 1 times'" cargo run`
//!
//! Steps, separated by `;` or new lines:
//! - `click <selector>`: pointer down and up at the centre of the element;
//! - `move <x> <y>`: the pointer moves there, nothing pressed (hover);
//! - `type <selector> '<text>'`: focus the field, then type the text;
//! - `key <name>`: a key press on the focused element (`Enter`, `Tab`, `a`,
//!   `Control+a`);
//! - `ime '<text>'`: an input method commits the text;
//! - `expect <selector> '<text>'`: the element's text (or value) contains it;
//! - `absent <selector>`, `count <selector> <n>`;
//! - `frames <n>`, `wait <ms>`;
//! - `scroll <selector> <dy>`: the wheel over the element, `dy` pixels;
//! - `dark`, `light`: the system theme;
//! - `shot <file.png>`: the window's pixels;
//! - `bench <n> [selector]`: n frames (clicking the selector): median and
//!   worst time, on stdout;
//! - `bench-type <selector> <n>`: n keys typed one by one into the field,
//!   each timed from the key to its painted frame (the runtime's answer
//!   included): median and worst, on stdout;
//! - `bench-scroll <selector> <n>`: n wheel notches, each timed to its
//!   painted frame;
//! - `print`: the page's text; `rects <selector>`: each match's box.
//!
//! Exits 0 when every step passed, 1 otherwise, with the reason on stderr.

use std::convert::Infallible;
use std::time::{Duration, Instant};

use kurbo::Vec2;
use rustx_runtime::host::{Config, Hooks, HostError};
use winit::event::MouseButton;
use winit::keyboard::{Key, ModifiersState, NamedKey};

use crate::Engine;
use crate::tree::Id;

/// One application in an engine with no window.
pub struct Session {
    engine: Engine,
    size: (u32, u32),
}

/// The key a script names: `Enter`, `ArrowLeft`, `a`, `Control+z`.
fn parse_key(name: &str) -> (Key, ModifiersState, Option<String>) {
    let mut mods = ModifiersState::empty();
    let mut parts: Vec<&str> = name.split('+').collect();
    let last = if name.ends_with("++") || name == "+" {
        "+"
    } else {
        parts.pop().unwrap_or("")
    };
    for m in parts {
        match m {
            "Control" | "Ctrl" => mods |= ModifiersState::CONTROL,
            "Shift" => mods |= ModifiersState::SHIFT,
            "Alt" => mods |= ModifiersState::ALT,
            "Meta" | "Super" => mods |= ModifiersState::META,
            _ => {}
        }
    }
    let named = match last {
        "Enter" => Some(NamedKey::Enter),
        "Tab" => Some(NamedKey::Tab),
        "Escape" => Some(NamedKey::Escape),
        "Backspace" => Some(NamedKey::Backspace),
        "Delete" => Some(NamedKey::Delete),
        "ArrowLeft" => Some(NamedKey::ArrowLeft),
        "ArrowRight" => Some(NamedKey::ArrowRight),
        "ArrowUp" => Some(NamedKey::ArrowUp),
        "ArrowDown" => Some(NamedKey::ArrowDown),
        "Home" => Some(NamedKey::Home),
        "End" => Some(NamedKey::End),
        "PageUp" => Some(NamedKey::PageUp),
        "PageDown" => Some(NamedKey::PageDown),
        "Space" => None,
        _ => None,
    };
    match named {
        Some(n) => {
            let text = match n {
                NamedKey::Enter => Some("\r".to_string()),
                NamedKey::Tab => Some("\t".to_string()),
                _ => None,
            };
            (Key::Named(n), mods, text)
        }
        None => {
            let c = if last == "Space" { " " } else { last };
            let text = (!mods.control_key() && !mods.meta_key()).then(|| c.to_string());
            (Key::Character(c.into()), mods, text)
        }
    }
}

fn median_worst(mut times: Vec<f64>) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    let median = times.get(times.len() / 2).copied().unwrap_or(0.0);
    (median, times.last().copied().unwrap_or(0.0))
}

impl Session {
    pub(crate) fn open(
        config: Config,
        hooks: Hooks,
        ids: Vec<String>,
        size: (u32, u32),
    ) -> Session {
        let mut engine = Engine::new(config, hooks, ids);
        if let Some(ids) = engine.ids.take() {
            rustx_runtime::engine::ready(ids);
        }
        let mut s = Session { engine, size };
        s.frames(3);
        s
    }

    /// One frame: the runtime runs, then what changed is painted.
    pub fn frame(&mut self) {
        self.engine.frame();
        self.render();
    }

    fn render(&mut self) {
        if self.engine.dirty.any() || self.engine.pixels.is_empty() {
            self.engine.render_frame(self.size.0, self.size.1, 1.0);
        }
        // A script sees the page with its pictures, as a window soon shows it.
        if self.engine.view.wait_images() {
            self.engine.dirty.layout = true;
            self.engine.render_frame(self.size.0, self.size.1, 1.0);
        }
    }

    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    fn wait(&mut self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            self.frame();
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    fn node(&self, selector: &str) -> Result<Id, String> {
        crate::css::query(&self.engine.tree, selector)
            .into_iter()
            .next()
            .ok_or_else(|| format!("nothing matches `{selector}`"))
    }

    /// An element's text, or a field's value.
    pub fn text(&self, selector: &str) -> Result<String, String> {
        let id = self.node(selector)?;
        let n = self.engine.tree.get(id);
        if matches!(n.tag.as_str(), "input" | "textarea" | "select") {
            return Ok(n.attr("value").unwrap_or("").to_string());
        }
        if let Some(r) = self.engine.view.rich.get(&id) {
            return Ok(r.editor.to_html());
        }
        Ok(self.engine.tree.text_of(id))
    }

    fn pointer_to(&mut self, x: f64, y: f64) {
        self.engine.pointer = (x, y);
        self.engine.pointer_moved();
    }

    fn centre(&mut self, selector: &str) -> Result<(f64, f64), String> {
        let id = self.node(selector)?;
        self.render();
        let r = self
            .engine
            .view
            .window_rect_of(id)
            .ok_or_else(|| format!("`{selector}` is not laid out"))?;
        Ok(((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0))
    }

    pub fn click(&mut self, selector: &str) -> Result<(), String> {
        let (x, y) = self.centre(selector)?;
        self.pointer_to(x, y);
        self.engine.button(true, MouseButton::Left);
        self.render();
        self.engine.button(false, MouseButton::Left);
        self.frames(2);
        Ok(())
    }

    pub fn key(&mut self, name: &str) {
        let (key, mods, text) = parse_key(name);
        self.engine.modifiers = mods;
        self.engine.key(key.clone(), text, true);
        self.engine.key(key, None, false);
        self.engine.modifiers = ModifiersState::empty();
    }

    fn focus_field(&mut self, selector: &str) -> Result<(), String> {
        let id = self.node(selector)?;
        if self.engine.view.state.focus != Some(id) {
            self.click(selector)?;
        }
        if self.engine.view.edit.as_ref().map(|e| e.node) != Some(id)
            && !self.engine.view.rich.contains_key(&id)
        {
            return Err(format!("`{selector}` takes no text"));
        }
        Ok(())
    }

    pub fn type_text(&mut self, selector: &str, text: &str) -> Result<(), String> {
        self.focus_field(selector)?;
        for c in text.chars() {
            self.key(&c.to_string());
            self.frame();
        }
        self.frames(2);
        Ok(())
    }

    /// What a person could click, laid out.
    fn clickables(&self) -> Vec<Id> {
        const SELECTOR: &str = "button, a, summary, label, select, input[type=checkbox], input[type=radio], input[type=submit], [role=button], [role=tab], [role=menuitem], [role=checkbox], [role=switch], [role=option], [tabindex]";
        let tree = &self.engine.tree;
        let mut out = crate::css::query(tree, SELECTOR);
        for n in tree.descendants(tree.root) {
            let runtime = tree.get(n).runtime;
            if runtime != 0
                && ["click", "pointerdown", "mousedown", "pointerup"]
                    .iter()
                    .any(|k| tree.listening.contains(&(runtime, k.to_string())))
            {
                out.push(n);
            }
        }
        out.sort_unstable();
        out.dedup();
        out.retain(|&n| {
            self.engine
                .view
                .rect_of(n)
                .is_some_and(|r| r.width() > 0.0 && r.height() > 0.0)
        });
        out
    }

    /// `n` clicks on what a person could click, picked with a fixed seed so a
    /// failure happens again on the next run.
    pub fn monkey(&mut self, n: usize, seed: u64) -> Result<(), String> {
        let mut state = seed.max(1);
        for _ in 0..n {
            self.frame();
            let targets = self.clickables();
            if targets.is_empty() {
                return Ok(());
            }
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let node = targets[(state % targets.len() as u64) as usize];
            let Some(r) = self.engine.view.rect_of(node) else {
                continue;
            };
            self.pointer_to((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
            self.engine.button(true, MouseButton::Left);
            self.engine.button(false, MouseButton::Left);
            self.frames(2);
        }
        Ok(())
    }

    /// The pixels as PNG; with `RUSTX_RENDERER=gpu` (feature `gpu`), the
    /// same scene painted by Vello on wgpu instead.
    pub fn screenshot(&mut self, path: &str) -> Result<(), String> {
        self.engine.dirty.paint = true;
        self.render();
        let (w, h) = self.size;
        #[cfg(feature = "gpu")]
        if std::env::var("RUSTX_RENDERER").as_deref() == Ok("gpu") {
            let (tree, view) = (&self.engine.tree, &self.engine.view);
            let scene =
                crate::damage::record(w, h, |s| view.paint(tree, s, kurbo::Affine::IDENTITY));
            let started = Instant::now();
            let pixels =
                crate::gpu::render_image(&scene, w, h).ok_or("no GPU device (wgpu found none)")?;
            eprintln!(
                "rustx-view headless: painted on the GPU in {:.1} ms",
                started.elapsed().as_secs_f64() * 1000.0
            );
            return write_png(path, w, h, &pixels);
        }
        write_png(path, w, h, &self.engine.pixels)
    }
}

pub(crate) fn write_png(path: &str, w: u32, h: u32, pixels: &[u8]) -> Result<(), String> {
    {
        let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(pixels).map_err(|e| e.to_string())
    }
}

impl Session {
    fn describe(&self, id: Id) -> String {
        let n = self.engine.tree.get(id);
        let mut out = format!("<{}", n.tag);
        if let Some(i) = n.attr("id") {
            out.push_str(&format!("#{i}"));
        }
        for c in n.attr("class").unwrap_or("").split_whitespace().take(3) {
            out.push_str(&format!(".{c}"));
        }
        let text: String = self
            .engine
            .tree
            .text_of(id)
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
        let quoted = || -> Result<(&str, &str), String> {
            let open = rest
                .find('\'')
                .ok_or_else(|| format!("`{step}`: the text goes between ' '"))?;
            let text = rest[open + 1..]
                .strip_suffix('\'')
                .ok_or_else(|| format!("`{step}`: the text is not closed"))?;
            Ok((rest[..open].trim(), text))
        };
        // `<selector> <n>`: the number is the last word.
        let counted = || -> Result<(&str, usize), String> {
            let (sel, n) = rest
                .rsplit_once(char::is_whitespace)
                .ok_or_else(|| format!("`{step}`: a selector and a number"))?;
            Ok((
                sel.trim(),
                n.parse().map_err(|_| format!("`{n}` is not a number"))?,
            ))
        };
        match verb {
            "click" => self.click(rest),
            "go" => {
                rustx_runtime::router::navigate(rest);
                self.frames(3);
                Ok(())
            }
            "monkey" => {
                let mut parts = rest.split_whitespace();
                let n = parts
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(|| format!("`{step}`: monkey <n> [seed]"))?;
                let seed = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0x5eed);
                self.monkey(n, seed)
            }
            "move" => {
                let mut xy = rest.split_whitespace().map(str::parse::<f64>);
                match (xy.next(), xy.next()) {
                    (Some(Ok(x)), Some(Ok(y))) => {
                        self.pointer_to(x, y);
                        self.frames(1);
                        Ok(())
                    }
                    _ => Err("move <x> <y>".into()),
                }
            }
            "type" => {
                let (sel, text) = quoted()?;
                self.type_text(sel, text)
            }
            "key" => {
                self.key(rest);
                self.frames(2);
                Ok(())
            }
            "ime" => {
                let (_, text) = quoted()?;
                self.engine.type_text(text);
                self.frames(2);
                Ok(())
            }
            "expect" => {
                let (sel, want) = quoted()?;
                let got = self.text(sel)?;
                if got.contains(want) {
                    Ok(())
                } else {
                    Err(format!("`{sel}` holds {got:?}, not {want:?}"))
                }
            }
            "absent" => match crate::css::query(&self.engine.tree, rest).first() {
                None => Ok(()),
                Some(&id) => Err(format!("{} is there", self.describe(id))),
            },
            "count" => {
                let (sel, n) = counted()?;
                let got = crate::css::query(&self.engine.tree, sel).len();
                if got == n {
                    Ok(())
                } else {
                    Err(format!("{got} match `{sel}`, not {n}"))
                }
            }
            "frames" => {
                self.frames(rest.parse().map_err(|_| "frames <n>")?);
                Ok(())
            }
            "wait" => {
                self.wait(rest.parse().map_err(|_| "wait <ms>")?);
                Ok(())
            }
            "scroll" => {
                let (sel, dy) = rest
                    .rsplit_once(char::is_whitespace)
                    .ok_or("scroll <selector> <dy>")?;
                let dy: f64 = dy.parse().map_err(|_| "scroll <selector> <dy>")?;
                let id = self.node(sel.trim())?;
                self.engine.scroll(id, Vec2::new(0.0, dy));
                self.frames(1);
                Ok(())
            }
            "dark" | "light" => {
                self.engine.view.dark = verb == "dark";
                self.engine.dirty.layout = true;
                self.frames(1);
                Ok(())
            }
            "shot" => self.screenshot(rest),
            "print" => {
                println!("{}", self.engine.tree.text_of(self.engine.tree.body()));
                Ok(())
            }
            "rects" => {
                for id in crate::css::query(&self.engine.tree, rest) {
                    let r = self.engine.view.rect_of(id).unwrap_or_default();
                    println!(
                        "{} {:.1} {:.1} {:.1} {:.1} {:?}",
                        self.engine.tree.get(id).tag,
                        r.x0,
                        r.y0,
                        r.width(),
                        r.height(),
                        self.engine.tree.get(id).attr("class").unwrap_or("")
                    );
                }
                Ok(())
            }
            "bench" => {
                let (n, sel) = rest
                    .split_once(char::is_whitespace)
                    .map_or((rest, None), |(n, s)| (n, Some(s.trim())));
                let n: usize = n.parse().map_err(|_| "bench <n> [selector]")?;
                let mut times = Vec::with_capacity(n);
                for _ in 0..n {
                    let t = Instant::now();
                    match sel {
                        Some(s) => self.click(s)?,
                        None => {
                            self.engine.dirty.layout = true;
                            self.frame();
                        }
                    }
                    times.push(t.elapsed().as_secs_f64() * 1000.0);
                }
                let (m, w) = median_worst(times);
                println!("bench: {n} frames, median {m:.2} ms, worst {w:.2} ms");
                Ok(())
            }
            "bench-type" => {
                let (sel, n) = counted()?;
                self.focus_field(sel)?;
                let mut times = Vec::with_capacity(n);
                for i in 0..n {
                    let c = (b'a' + (i % 26) as u8) as char;
                    let t = Instant::now();
                    self.key(&c.to_string());
                    self.frame();
                    times.push(t.elapsed().as_secs_f64() * 1000.0);
                }
                let (m, w) = median_worst(times);
                println!("bench-type: {n} keys, median {m:.3} ms, worst {w:.3} ms");
                Ok(())
            }
            "bench-scroll" => {
                let (sel, n) = counted()?;
                let id = self.node(sel)?;
                let mut times = Vec::with_capacity(n);
                for _ in 0..n {
                    let t = Instant::now();
                    self.engine.scroll(id, Vec2::new(0.0, 48.0));
                    self.frame();
                    times.push(t.elapsed().as_secs_f64() * 1000.0);
                }
                let (m, w) = median_worst(times);
                println!("bench-scroll: {n} notches, median {m:.3} ms, worst {w:.3} ms");
                Ok(())
            }
            other => Err(format!(
                "`{other}` is not a step (click, move, type, key, ime, expect, absent, count, frames, wait, scroll, dark, light, shot, print, rects, bench, bench-type, bench-scroll)"
            )),
        }
    }

    pub fn run_script(&mut self, script: &str) -> Result<(), String> {
        for step in script
            .split([';', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.step(step).map_err(|e| format!("{step}: {e}"))?;
        }
        Ok(())
    }
}

/// The runner `RUSTX_HEADLESS` puts in place of the window.
pub(crate) fn run(config: Config, hooks: Hooks, ids: Vec<String>) -> Result<Infallible, HostError> {
    // A process a headless run starts (a relaunch, a second window) does
    // nothing, as on rustx-native; and files go to a folder of the run's own.
    if std::env::var_os("RUSTX_HEADLESS_PARENT").is_some() {
        eprintln!("rustx-view headless: started by a headless run, so not running");
        std::process::exit(0);
    }
    let dir = std::env::temp_dir().join(format!("rustx-headless-{}", std::process::id()));
    for sub in ["data", "config", "state"] {
        let _ = std::fs::create_dir_all(dir.join(sub));
    }
    // SAFETY: at start-up, before this run starts threads of its own.
    unsafe {
        std::env::set_var("RUSTX_HEADLESS_PARENT", std::process::id().to_string());
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
        std::env::set_var("XDG_STATE_HOME", dir.join("state"));
    }
    let script = std::env::var("RUSTX_HEADLESS").unwrap_or_default();
    let (w, h) = std::env::var("RUSTX_HEADLESS_SIZE")
        .ok()
        .and_then(|s| {
            s.split_once('x')
                .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        })
        .unwrap_or((config.size.0.max(1), config.size.1.max(1)));
    let mut session = Session::open(config, hooks, ids, (w, h));
    match session.run_script(&script) {
        Ok(()) => {
            eprintln!("rustx-view headless: ok");
            rustx_runtime::engine::shut_down();
            std::process::exit(0)
        }
        Err(why) => {
            eprintln!("rustx-view headless: FAILED: {why}");
            eprintln!(
                "--- the page's text:\n{}",
                session.engine.tree.text_of(session.engine.tree.body())
            );
            std::process::exit(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_with_their_modifiers() {
        let (k, m, t) = parse_key("Control+z");
        assert_eq!(k, Key::Character("z".into()));
        assert!(m.control_key());
        assert_eq!(t, None);
        let (k, _, t) = parse_key("a");
        assert_eq!(k, Key::Character("a".into()));
        assert_eq!(t.as_deref(), Some("a"));
        assert_eq!(parse_key("Enter").0, Key::Named(NamedKey::Enter));
        assert_eq!(parse_key("Shift+Tab").1, ModifiersState::SHIFT);
    }
}

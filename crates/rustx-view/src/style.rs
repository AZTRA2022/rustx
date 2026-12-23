//! Declarations (`display:flex;gap:8px`) read into what layout and paint
//! need, without a CSS engine: an element's tag defaults, then the rules
//! that matched it (`css.rs`), then its `style` attribute, later winning.

use std::collections::HashMap;
use std::rc::Rc;

use peniko::Color;
use taffy::prelude::*;
use taffy::{Overflow, Point};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Cursor {
    #[default]
    Default,
    Pointer,
    Text,
    Move,
    NotAllowed,
    Grab,
    ResizeRow,
    ResizeCol,
}

/// The values a child takes from its parent.
#[derive(Clone, Debug)]
pub struct Inherited {
    pub color: Color,
    pub font_size: f32,
    pub font_weight: f32,
    pub font_family: String,
    pub line_height: Option<f32>,
    pub letter_spacing: f32,
    pub monospace: bool,
    pub italic: bool,
    pub align: Align,
    pub nowrap: bool,
    pub cursor: Cursor,
    pub invisible: bool,
    pub underline: bool,
    pub strike: bool,
    pub upper: bool,
    pub vars: Rc<HashMap<String, String>>,
}

impl Default for Inherited {
    fn default() -> Self {
        Self {
            color: Color::BLACK,
            font_size: 16.0,
            font_weight: 400.0,
            font_family: "Inter, system-ui, sans-serif".into(),
            line_height: None,
            letter_spacing: 0.0,
            monospace: false,
            italic: false,
            align: Align::Start,
            nowrap: false,
            cursor: Cursor::Default,
            invisible: false,
            underline: false,
            strike: false,
            upper: false,
            vars: Rc::new(HashMap::new()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    /// CSS degrees: 180 is top to bottom.
    pub angle: f64,
    pub stops: Vec<(f32, Color)>,
}

/// One element's resolved style.
#[derive(Clone, Debug)]
pub struct Computed {
    pub layout: Style,
    pub hidden: bool,
    pub inline: bool,
    pub text: Inherited,
    pub background: Option<Color>,
    pub gradient: Option<Gradient>,
    /// Top, right, bottom, left.
    pub border_colors: [Color; 4],
    pub radius: f64,
    pub opacity: f32,
    pub z_index: i32,
    pub fixed: bool,
    pub shadow: Option<Shadow>,
    pub outline: Option<(f64, Color)>,
    pub scroll: (bool, bool),
    pub clip: bool,
    pub ellipsis: bool,
    pub list_marker: bool,
    pub no_pointer: bool,
    pub backdrop_blur: bool,
    pub fill: Option<String>,
    pub stroke: Option<String>,
}

impl Computed {
    pub fn border_width(&self, side: usize) -> f64 {
        let b = &self.layout.border;
        let v = [b.top, b.right, b.bottom, b.left][side].into_raw();
        if v.tag() == taffy::CompactLength::LENGTH_TAG { v.value() as f64 } else { 0.0 }
    }

    pub fn has_border(&self) -> bool {
        (0..4).any(|s| self.border_width(s) > 0.0)
    }
}

/// The theme's variables (`base.rs` of rustx-webview), read before the page's sheets.
pub const THEME: &str = ":root{--rx-bg:#fff;--rx-fg:#000;--rx-muted:#666;--rx-border:#eaeaea;--rx-accent:#0070f3;--rx-danger:#c62a2f}
@media (prefers-color-scheme:dark){:root{--rx-bg:#000;--rx-fg:#fff;--rx-muted:#a1a1a1;--rx-border:#333;--rx-accent:#3291ff;--rx-danger:#ff6369}}
:root[data-rx-theme=light]{--rx-bg:#fff;--rx-fg:#000;--rx-muted:#666;--rx-border:#eaeaea;--rx-accent:#0070f3;--rx-danger:#c62a2f}
:root[data-rx-theme=dark]{--rx-bg:#000;--rx-fg:#fff;--rx-muted:#a1a1a1;--rx-border:#333;--rx-accent:#3291ff;--rx-danger:#ff6369}";

/// `var(--x, fallback)` replaced by its value, nested ones included.
pub fn substitute(value: &str, vars: &HashMap<String, String>) -> String {
    let mut out = value.to_string();
    for _ in 0..16 {
        let Some(at) = out.find("var(") else { break };
        let mut depth = 0;
        let mut end = None;
        for (i, c) in out[at..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(at + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        let inner = &out[at + 4..end];
        let (name, fallback) = inner.split_once(',').unwrap_or((inner, ""));
        let got = vars.get(name.trim()).cloned().unwrap_or_else(|| fallback.trim().to_string());
        out.replace_range(at..=end, &got);
    }
    out
}

fn named(v: &str) -> Option<Color> {
    let rgb = Color::from_rgb8;
    Some(match v {
        "black" => Color::BLACK,
        "white" => Color::WHITE,
        "red" => rgb(255, 0, 0),
        "green" => rgb(0, 128, 0),
        "blue" => rgb(0, 0, 255),
        "gray" | "grey" => rgb(128, 128, 128),
        "silver" => rgb(192, 192, 192),
        "orange" => rgb(255, 165, 0),
        "yellow" => rgb(255, 255, 0),
        "purple" => rgb(128, 0, 128),
        "pink" => rgb(255, 192, 203),
        "navy" => rgb(0, 0, 128),
        "teal" => rgb(0, 128, 128),
        "crimson" => rgb(220, 20, 60),
        "gold" => rgb(255, 215, 0),
        "tomato" => rgb(255, 99, 71),
        "dodgerblue" => rgb(30, 144, 255),
        "limegreen" => rgb(50, 205, 50),
        "whitesmoke" => rgb(245, 245, 245),
        "dimgray" | "dimgrey" => rgb(105, 105, 105),
        "darkgray" | "darkgrey" => rgb(169, 169, 169),
        "lightgray" | "lightgrey" => rgb(211, 211, 211),
        _ => return None,
    })
}

pub fn color(value: &str, current: Color) -> Option<Color> {
    let v = value.trim().to_ascii_lowercase();
    if v == "currentcolor" || v == "inherit" {
        return Some(current);
    }
    if v == "transparent" || v == "none" {
        return Some(Color::TRANSPARENT);
    }
    if let Some(hex) = v.strip_prefix('#') {
        let digit = |i: usize, n: usize| u8::from_str_radix(hex.get(i..i + n)?, 16).ok();
        let (r, g, b, a) = match hex.len() {
            3 | 4 => {
                let one = |i| digit(i, 1).map(|d| d * 17);
                (one(0)?, one(1)?, one(2)?, if hex.len() == 4 { one(3)? } else { 255 })
            }
            6 | 8 => (digit(0, 2)?, digit(2, 2)?, digit(4, 2)?, if hex.len() == 8 { digit(6, 2)? } else { 255 }),
            _ => return None,
        };
        return Some(Color::from_rgba8(r, g, b, a));
    }
    let args = |s: &str| -> Vec<(f32, bool)> {
        s.trim_end_matches(')')
            .split([',', ' ', '/'])
            .filter(|p| !p.is_empty())
            .filter_map(|p| {
                let p = p.trim();
                let pct = p.ends_with('%');
                p.trim_end_matches('%').trim_end_matches("deg").parse().ok().map(|n| (n, pct))
            })
            .collect()
    };
    let alpha = |a: Option<&(f32, bool)>| a.map_or(1.0, |(n, pct)| if *pct { n / 100.0 } else { *n }).clamp(0.0, 1.0);
    if let Some(a) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")) {
        let p = args(a);
        let ch = |i: usize| p.get(i).map(|(n, pct)| if *pct { n * 2.55 } else { *n });
        return Some(Color::from_rgba8(ch(0)?.clamp(0.0, 255.0) as u8, ch(1)?.clamp(0.0, 255.0) as u8, ch(2)?.clamp(0.0, 255.0) as u8, (alpha(p.get(3)) * 255.0).round() as u8));
    }
    if let Some(a) = v.strip_prefix("hsla(").or_else(|| v.strip_prefix("hsl(")) {
        let p = args(a);
        let (h, s, l) = (p.first()?.0 / 360.0, p.get(1)?.0 / 100.0, p.get(2)?.0 / 100.0);
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let pp = 2.0 * l - q;
        let f = |mut t: f32| {
            t = t.rem_euclid(1.0);
            if t < 1.0 / 6.0 {
                pp + (q - pp) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                pp + (q - pp) * (2.0 / 3.0 - t) * 6.0
            } else {
                pp
            }
        };
        let c = |x: f32| (x * 255.0).round() as u8;
        return Some(Color::from_rgba8(c(f(h + 1.0 / 3.0)), c(f(h)), c(f(h - 1.0 / 3.0)), (alpha(p.get(3)) * 255.0).round() as u8));
    }
    named(&v)
}

/// A length in px: `12px`, `1.5rem`, `2em`, `50vh`, `calc(100px - 1rem)`.
pub fn px(value: &str, font_size: f32, viewport: (f32, f32)) -> Option<f32> {
    let v = value.trim();
    let num = |s: &str| s.trim().parse::<f32>().ok();
    if let Some(inner) = v.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')) {
        return calc(inner, font_size, viewport);
    }
    if let Some(n) = v.strip_suffix("px") {
        return num(n);
    }
    if let Some(n) = v.strip_suffix("rem") {
        return num(n).map(|n| n * 16.0);
    }
    if let Some(n) = v.strip_suffix("em") {
        return num(n).map(|n| n * font_size);
    }
    if let Some(n) = v.strip_suffix("vh") {
        return num(n).map(|n| n * viewport.1 / 100.0);
    }
    if let Some(n) = v.strip_suffix("vw") {
        return num(n).map(|n| n * viewport.0 / 100.0);
    }
    if let Some(n) = v.strip_suffix("pt") {
        return num(n).map(|n| n * 4.0 / 3.0);
    }
    num(v)
}

/// `a + b - c`, `a * n`, `a / n` of absolute lengths.
fn calc(inner: &str, fs: f32, vp: (f32, f32)) -> Option<f32> {
    let tokens: Vec<&str> = inner.split_whitespace().collect();
    let mut total = px(tokens.first()?, fs, vp)?;
    let mut i = 1;
    while i + 1 < tokens.len() {
        let rhs = tokens[i + 1];
        match tokens[i] {
            "+" => total += px(rhs, fs, vp)?,
            "-" => total -= px(rhs, fs, vp)?,
            "*" => total *= rhs.parse::<f32>().ok()?,
            "/" => total /= rhs.parse::<f32>().ok()?,
            _ => return None,
        }
        i += 2;
    }
    Some(total)
}

fn lpa(value: &str, fs: f32, vp: (f32, f32)) -> Option<LengthPercentageAuto> {
    let v = value.trim();
    if v == "auto" {
        return Some(LengthPercentageAuto::auto());
    }
    if let Some(p) = v.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|p| LengthPercentageAuto::percent(p / 100.0));
    }
    px(v, fs, vp).map(LengthPercentageAuto::length)
}

fn lp(value: &str, fs: f32, vp: (f32, f32)) -> Option<LengthPercentage> {
    let v = value.trim();
    if let Some(p) = v.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|p| LengthPercentage::percent(p / 100.0));
    }
    px(v, fs, vp).map(LengthPercentage::length)
}

fn dim(value: &str, fs: f32, vp: (f32, f32)) -> Option<Dimension> {
    let v = value.trim();
    if matches!(v, "auto" | "fit-content" | "max-content" | "min-content") {
        return Some(Dimension::auto());
    }
    if let Some(p) = v.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|p| Dimension::percent(p / 100.0));
    }
    px(v, fs, vp).map(Dimension::length)
}

/// `a b c d` as CSS's top, right, bottom, left.
fn sides<T: Copy>(value: &str, one: impl Fn(&str) -> Option<T>) -> Option<Rect<T>> {
    let v: Vec<T> = split_values(value).iter().map(|s| one(s)).collect::<Option<_>>()?;
    let (t, r, b, l) = match v.as_slice() {
        [a] => (*a, *a, *a, *a),
        [a, b] => (*a, *b, *a, *b),
        [a, b, c] => (*a, *b, *c, *b),
        [a, b, c, d] => (*a, *b, *c, *d),
        _ => return None,
    };
    Some(Rect { left: l, right: r, top: t, bottom: b })
}

/// Whitespace-separated values, a function call (`rgba(…)`) kept whole.
pub fn split_values(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0;
    for c in value.chars() {
        match c {
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth -= 1;
                cur.push(c);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn align(value: &str) -> Option<AlignItems> {
    Some(match value.trim() {
        "center" => AlignItems::CENTER,
        "flex-start" | "start" | "self-start" | "left" => AlignItems::FLEX_START,
        "flex-end" | "end" | "self-end" | "right" => AlignItems::FLEX_END,
        "stretch" | "normal" => AlignItems::STRETCH,
        "baseline" => AlignItems::BASELINE,
        _ => return None,
    })
}

fn justify(value: &str) -> Option<JustifyContent> {
    Some(match value.trim() {
        "center" => JustifyContent::CENTER,
        "flex-start" | "start" | "left" | "normal" => JustifyContent::FLEX_START,
        "flex-end" | "end" | "right" => JustifyContent::FLEX_END,
        "space-between" => JustifyContent::SPACE_BETWEEN,
        "space-around" => JustifyContent::SPACE_AROUND,
        "space-evenly" => JustifyContent::SPACE_EVENLY,
        "stretch" => JustifyContent::STRETCH,
        _ => return None,
    })
}

fn track(value: &str, fs: f32, vp: (f32, f32)) -> Option<GridTemplateComponent<String>> {
    let v = value.trim();
    if let Some(n) = v.strip_suffix("fr") {
        return n.parse::<f32>().ok().map(|n| minmax(length(0.0), fr(n)));
    }
    if matches!(v, "auto" | "min-content" | "max-content") {
        return Some(auto());
    }
    if let Some(args) = v.strip_prefix("minmax(").and_then(|s| s.strip_suffix(')')) {
        let (lo, hi) = args.split_once(',')?;
        let lo = px(lo, fs, vp).map(length).unwrap_or(auto());
        let hi = hi.trim();
        let hi = match hi.strip_suffix("fr") {
            Some(n) => fr(n.parse::<f32>().ok()?),
            None => px(hi, fs, vp).map(length).unwrap_or(auto()),
        };
        return Some(minmax(lo, hi));
    }
    if let Some(p) = v.strip_suffix('%') {
        return p.parse::<f32>().ok().map(|p| percent(p / 100.0));
    }
    px(v, fs, vp).map(length)
}

/// `repeat(3, 1fr) 200px` into its tracks.
fn tracks(value: &str, fs: f32, vp: (f32, f32)) -> Vec<GridTemplateComponent<String>> {
    let mut out = Vec::new();
    for part in split_values(value) {
        if let Some(args) = part.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
            if let Some((n, t)) = args.split_once(',')
                && let Ok(n) = n.trim().parse::<usize>()
            {
                let one: Vec<_> = split_values(t).iter().filter_map(|x| track(x, fs, vp)).collect();
                for _ in 0..n {
                    out.extend(one.iter().cloned());
                }
            }
        } else if let Some(t) = track(&part, fs, vp) {
            out.push(t);
        }
    }
    out
}

fn placement(value: &str) -> Line<GridPlacement<String>> {
    let parse = |s: &str| -> GridPlacement<String> {
        let s = s.trim();
        if let Some(n) = s.strip_prefix("span") {
            return n.trim().parse::<u16>().map(span).unwrap_or(GridPlacement::Auto);
        }
        s.parse::<i16>().map(line).unwrap_or(GridPlacement::Auto)
    };
    match value.split_once('/') {
        Some((a, b)) => Line { start: parse(a), end: parse(b) },
        None => Line { start: parse(value), end: GridPlacement::Auto },
    }
}

fn split_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

fn gradient(value: &str, current: Color) -> Option<Gradient> {
    let inner = value.trim().strip_prefix("linear-gradient(")?;
    let inner = &inner[..inner.rfind(')')?];
    let parts = split_commas(inner);
    let mut angle = 180.0;
    let mut stops_from = 0;
    if let Some(first) = parts.first() {
        let f = first.trim();
        if let Some(d) = f.strip_suffix("deg") {
            angle = d.parse().ok()?;
            stops_from = 1;
        } else if let Some(dir) = f.strip_prefix("to ") {
            angle = match dir.trim() {
                "top" => 0.0,
                "right" => 90.0,
                "bottom" => 180.0,
                "left" => 270.0,
                "bottom right" | "right bottom" => 135.0,
                "top right" | "right top" => 45.0,
                "bottom left" | "left bottom" => 225.0,
                _ => 315.0,
            };
            stops_from = 1;
        }
    }
    let raw: Vec<(Option<f32>, Color)> = parts[stops_from..]
        .iter()
        .filter_map(|p| {
            let vals = split_values(p);
            let c = color(vals.first()?, current)?;
            let at = vals.get(1).and_then(|v| v.strip_suffix('%')).and_then(|v| v.parse::<f32>().ok()).map(|v| v / 100.0);
            Some((at, c))
        })
        .collect();
    if raw.len() < 2 {
        return None;
    }
    let n = raw.len() - 1;
    let stops = raw.iter().enumerate().map(|(i, (at, c))| (at.unwrap_or(i as f32 / n as f32), *c)).collect();
    Some(Gradient { angle, stops })
}

fn shadow(value: &str, current: Color, fs: f32, vp: (f32, f32)) -> Option<Shadow> {
    // The first shadow of a list; `inset` ones are not drawn.
    let first = split_commas(value).into_iter().find(|s| !s.contains("inset"))?;
    let mut lens = Vec::new();
    let mut col = Color::from_rgba8(0, 0, 0, 64);
    for v in split_values(first) {
        if let Some(l) = px(&v, fs, vp) {
            lens.push(l as f64);
        } else if let Some(c) = color(&v, current) {
            col = c;
        }
    }
    if lens.len() < 2 {
        return None;
    }
    Some(Shadow { x: lens[0], y: lens[1], blur: *lens.get(2).unwrap_or(&0.0), spread: *lens.get(3).unwrap_or(&0.0), color: col })
}

/// The elements whose content flows as text.
pub const INLINE: &[&str] = &["span", "a", "code", "b", "strong", "em", "i", "small", "label", "kbd", "abbr", "u", "s", "sub", "sup", "mark", "time", "q", "cite", "del", "samp"];

/// An element's style: its tag's defaults, then `declarations` in cascade
/// order (matched rules by specificity, then the `style` attribute).
pub fn compute(tag: &str, declarations: &[&str], parent: &Inherited, viewport: (f32, f32)) -> Computed {
    let mut text = parent.clone();
    let mut c = Computed {
        layout: Style { display: Display::Block, ..Default::default() },
        hidden: matches!(tag, "head" | "script" | "style" | "title" | "meta" | "link" | "template" | "noscript"),
        inline: INLINE.contains(&tag),
        text: parent.clone(),
        background: None,
        gradient: None,
        border_colors: [parent.color; 4],
        radius: 0.0,
        opacity: 1.0,
        z_index: 0,
        fixed: false,
        shadow: None,
        outline: None,
        scroll: (false, false),
        clip: false,
        ellipsis: false,
        list_marker: tag == "li",
        no_pointer: false,
        backdrop_blur: false,
        fill: None,
        stroke: None,
    };
    let px1 = length(1.0);
    let edge = |v: f32| Rect { left: zero(), right: zero(), top: length(v), bottom: length(v) };
    // Element defaults: an abridged user-agent sheet.
    match tag {
        "h1" => {
            text.font_size = parent.font_size * 2.0;
            text.font_weight = 700.0;
            c.layout.margin = edge(0.67 * text.font_size);
        }
        "h2" => {
            text.font_size = parent.font_size * 1.5;
            text.font_weight = 700.0;
            c.layout.margin = edge(0.83 * text.font_size);
        }
        "h3" => {
            text.font_size = parent.font_size * 1.17;
            text.font_weight = 700.0;
            c.layout.margin = edge(text.font_size);
        }
        "h4" | "h5" | "h6" => {
            text.font_weight = 700.0;
            c.layout.margin = edge(1.33 * text.font_size);
        }
        "p" | "blockquote" | "figure" | "dl" => c.layout.margin = edge(text.font_size),
        "b" | "strong" | "th" => text.font_weight = 700.0,
        "em" | "i" | "cite" => text.italic = true,
        "u" => text.underline = true,
        "s" | "del" => text.strike = true,
        "small" => text.font_size = parent.font_size * 0.83,
        "code" | "pre" | "kbd" | "samp" => text.monospace = true,
        "a" => text.cursor = Cursor::Pointer,
        "button" | "select" => {
            c.layout.padding = Rect { left: length(6.0), right: length(6.0), top: px1, bottom: px1 };
            c.layout.border = Rect { left: length(2.0), right: length(2.0), top: length(2.0), bottom: length(2.0) };
            c.background = Some(Color::from_rgb8(0xef, 0xef, 0xef));
            c.border_colors = [Color::from_rgb8(0x76, 0x76, 0x76); 4];
            text.font_size = 13.3333;
            text.font_weight = 400.0;
            text.align = Align::Center;
            text.cursor = Cursor::Default;
            text.nowrap = true;
            c.inline = false;
            c.layout.display = Display::Flex;
            c.layout.justify_content = JustifyContent::CENTER;
            c.layout.align_items = AlignItems::CENTER;
        }
        "input" | "textarea" => {
            c.layout.padding = Rect { left: length(2.0), right: length(2.0), top: px1, bottom: px1 };
            c.layout.border = Rect { left: length(2.0), right: length(2.0), top: length(2.0), bottom: length(2.0) };
            c.background = Some(Color::WHITE);
            c.border_colors = [Color::from_rgb8(0x76, 0x76, 0x76); 4];
            text.font_size = 13.3333;
            text.font_weight = 400.0;
            text.cursor = Cursor::Text;
            text.nowrap = tag == "input";
            text.align = Align::Start;
            c.inline = false;
            c.clip = true;
            if tag == "textarea" {
                c.layout.size.height = length(36.0);
            }
            c.layout.size.width = length(if tag == "input" { 150.0 } else { 180.0 });
        }
        "ol" | "ul" | "menu" => {
            c.layout.padding.left = length(40.0);
            c.layout.margin = edge(16.0);
        }
        "hr" => {
            c.layout.border.top = px1;
            c.border_colors = [Color::from_rgb8(0xcc, 0xcc, 0xcc); 4];
            c.layout.margin = edge(8.0);
        }
        "img" | "svg" | "canvas" | "video" => c.inline = false,
        _ => {}
    }
    // Custom properties first: a declaration may use one set beside it.
    let mut vars: Option<HashMap<String, String>> = None;
    for decls in declarations {
        for decl in decls.split(';') {
            if let Some((name, value)) = decl.split_once(':')
                && name.trim().starts_with("--")
            {
                vars.get_or_insert_with(|| (*parent.vars).clone()).insert(name.trim().to_string(), value.trim().to_string());
            }
        }
    }
    if let Some(v) = vars {
        text.vars = Rc::new(v);
    }
    let vars = text.vars.clone();
    let mut border_width: [Option<f32>; 4] = [None; 4];
    let mut list_style_none = false;
    for decls in declarations {
        for decl in decls.split(';') {
            let Some((name, value)) = decl.split_once(':') else { continue };
            let name = name.trim().to_ascii_lowercase();
            if name.starts_with("--") {
                continue;
            }
            let value = substitute(value.trim(), &vars);
            let value = value.trim_end_matches("!important").trim();
            let fs = text.font_size;
            let l = &mut c.layout;
            match name.as_str() {
                "display" => match value {
                    "none" => c.hidden = true,
                    "flex" | "inline-flex" => {
                        l.display = Display::Flex;
                        c.inline = false;
                        c.hidden = false;
                    }
                    "grid" | "inline-grid" => {
                        l.display = Display::Grid;
                        c.inline = false;
                        c.hidden = false;
                    }
                    "block" | "inline-block" | "list-item" | "flow-root" | "table" | "table-row" | "table-cell" | "table-row-group" | "table-header-group" => {
                        l.display = Display::Block;
                        c.inline = false;
                        c.hidden = false;
                    }
                    "inline" => {
                        c.inline = true;
                        c.hidden = false;
                    }
                    _ => {}
                },
                "visibility" => text.invisible = value == "hidden" || value == "collapse",
                "pointer-events" => c.no_pointer = value == "none",
                "flex-direction" => {
                    l.flex_direction = match value {
                        "column" => FlexDirection::Column,
                        "row-reverse" => FlexDirection::RowReverse,
                        "column-reverse" => FlexDirection::ColumnReverse,
                        _ => FlexDirection::Row,
                    }
                }
                "flex-wrap" => l.flex_wrap = if value == "wrap" { FlexWrap::Wrap } else { FlexWrap::NoWrap },
                "flex-flow" => {
                    for v in value.split_whitespace() {
                        match v {
                            "column" => l.flex_direction = FlexDirection::Column,
                            "row" => l.flex_direction = FlexDirection::Row,
                            "wrap" => l.flex_wrap = FlexWrap::Wrap,
                            _ => {}
                        }
                    }
                }
                "flex" => {
                    let parts = split_values(value);
                    match parts.as_slice() {
                        [one] if one == "none" => {
                            l.flex_grow = 0.0;
                            l.flex_shrink = 0.0;
                            l.flex_basis = Dimension::auto();
                        }
                        [one] if one == "auto" => {
                            l.flex_grow = 1.0;
                            l.flex_shrink = 1.0;
                            l.flex_basis = Dimension::auto();
                        }
                        [g] => {
                            if let Ok(g) = g.parse() {
                                l.flex_grow = g;
                                l.flex_shrink = 1.0;
                                l.flex_basis = Dimension::percent(0.0);
                            } else if let Some(b) = dim(g, fs, viewport) {
                                l.flex_grow = 1.0;
                                l.flex_basis = b;
                            }
                        }
                        [g, s] => {
                            l.flex_grow = g.parse().unwrap_or(0.0);
                            match s.parse() {
                                Ok(s) => {
                                    l.flex_shrink = s;
                                    l.flex_basis = Dimension::percent(0.0);
                                }
                                Err(_) => l.flex_basis = dim(s, fs, viewport).unwrap_or(Dimension::auto()),
                            }
                        }
                        [g, s, b, ..] => {
                            l.flex_grow = g.parse().unwrap_or(0.0);
                            l.flex_shrink = s.parse().unwrap_or(1.0);
                            l.flex_basis = dim(b, fs, viewport).unwrap_or(Dimension::auto());
                        }
                        _ => {}
                    }
                }
                "flex-grow" => l.flex_grow = value.parse().unwrap_or(0.0),
                "flex-shrink" => l.flex_shrink = value.parse().unwrap_or(1.0),
                "flex-basis" => l.flex_basis = dim(value, fs, viewport).unwrap_or(l.flex_basis),
                "align-items" => l.align_items = align(value).unwrap_or(l.align_items),
                "align-self" => l.align_self = align(value),
                "justify-items" => l.justify_items = align(value).unwrap_or(l.justify_items),
                "justify-self" => l.justify_self = align(value),
                "justify-content" => l.justify_content = justify(value).unwrap_or(l.justify_content),
                "align-content" => l.align_content = justify(value).unwrap_or(l.align_content),
                "place-items" => {
                    if let Some(a) = align(value.split_whitespace().next().unwrap_or("")) {
                        l.align_items = a;
                        l.justify_items = a;
                    }
                }
                "place-content" => {
                    if let Some(j) = justify(value.split_whitespace().next().unwrap_or("")) {
                        l.align_content = j;
                        l.justify_content = j;
                    }
                }
                "place-self" => {
                    let a = align(value.split_whitespace().next().unwrap_or(""));
                    l.align_self = a;
                    l.justify_self = a;
                }
                "gap" | "grid-gap" => {
                    let parts = split_values(value);
                    if let (Some(r), Some(cg)) = (parts.first().and_then(|p| lp(p, fs, viewport)), parts.last().and_then(|p| lp(p, fs, viewport))) {
                        l.gap = Size { width: cg, height: r };
                    }
                }
                "row-gap" => l.gap.height = lp(value, fs, viewport).unwrap_or(l.gap.height),
                "column-gap" => l.gap.width = lp(value, fs, viewport).unwrap_or(l.gap.width),
                "width" => l.size.width = dim(value, fs, viewport).unwrap_or(l.size.width),
                "height" => l.size.height = dim(value, fs, viewport).unwrap_or(l.size.height),
                "min-width" => l.min_size.width = lpa(value, fs, viewport).unwrap_or(l.min_size.width),
                "min-height" => l.min_size.height = lpa(value, fs, viewport).unwrap_or(l.min_size.height),
                "max-width" => l.max_size.width = if value == "none" { LengthPercentageAuto::auto() } else { lpa(value, fs, viewport).unwrap_or(l.max_size.width) },
                "max-height" => l.max_size.height = if value == "none" { LengthPercentageAuto::auto() } else { lpa(value, fs, viewport).unwrap_or(l.max_size.height) },
                "aspect-ratio" => {
                    l.aspect_ratio = match value.split_once('/') {
                        Some((a, b)) => a.trim().parse::<f32>().ok().zip(b.trim().parse::<f32>().ok()).map(|(a, b)| a / b),
                        None => value.parse().ok(),
                    }
                }
                "padding" => {
                    if let Some(r) = sides(value, |v| lp(v, fs, viewport)) {
                        l.padding = r;
                    }
                }
                "padding-left" | "padding-inline-start" => l.padding.left = lp(value, fs, viewport).unwrap_or(l.padding.left),
                "padding-right" | "padding-inline-end" => l.padding.right = lp(value, fs, viewport).unwrap_or(l.padding.right),
                "padding-top" | "padding-block-start" => l.padding.top = lp(value, fs, viewport).unwrap_or(l.padding.top),
                "padding-bottom" | "padding-block-end" => l.padding.bottom = lp(value, fs, viewport).unwrap_or(l.padding.bottom),
                "padding-inline" | "padding-block" => {
                    let parts = split_values(value);
                    if let (Some(a), Some(b)) = (parts.first().and_then(|p| lp(p, fs, viewport)), parts.last().and_then(|p| lp(p, fs, viewport))) {
                        if name == "padding-inline" {
                            (l.padding.left, l.padding.right) = (a, b);
                        } else {
                            (l.padding.top, l.padding.bottom) = (a, b);
                        }
                    }
                }
                "margin" => {
                    if let Some(r) = sides(value, |v| lpa(v, fs, viewport)) {
                        l.margin = r;
                    }
                }
                "margin-left" | "margin-inline-start" => l.margin.left = lpa(value, fs, viewport).unwrap_or(l.margin.left),
                "margin-right" | "margin-inline-end" => l.margin.right = lpa(value, fs, viewport).unwrap_or(l.margin.right),
                "margin-top" | "margin-block-start" => l.margin.top = lpa(value, fs, viewport).unwrap_or(l.margin.top),
                "margin-bottom" | "margin-block-end" => l.margin.bottom = lpa(value, fs, viewport).unwrap_or(l.margin.bottom),
                "margin-inline" | "margin-block" => {
                    let parts = split_values(value);
                    if let (Some(a), Some(b)) = (parts.first().and_then(|p| lpa(p, fs, viewport)), parts.last().and_then(|p| lpa(p, fs, viewport))) {
                        if name == "margin-inline" {
                            (l.margin.left, l.margin.right) = (a, b);
                        } else {
                            (l.margin.top, l.margin.bottom) = (a, b);
                        }
                    }
                }
                "box-sizing" => l.box_sizing = if value == "content-box" { BoxSizing::ContentBox } else { BoxSizing::BorderBox },
                "position" => {
                    c.fixed = value == "fixed";
                    l.position = if matches!(value, "absolute" | "fixed") { Position::Absolute } else { Position::Relative };
                }
                "inset" => {
                    if let Some(r) = sides(value, |v| lpa(v, fs, viewport)) {
                        l.inset = r;
                    }
                }
                "top" => l.inset.top = lpa(value, fs, viewport).unwrap_or(l.inset.top),
                "left" => l.inset.left = lpa(value, fs, viewport).unwrap_or(l.inset.left),
                "right" => l.inset.right = lpa(value, fs, viewport).unwrap_or(l.inset.right),
                "bottom" => l.inset.bottom = lpa(value, fs, viewport).unwrap_or(l.inset.bottom),
                "z-index" => c.z_index = value.parse().unwrap_or(0),
                "overflow" | "overflow-x" | "overflow-y" => {
                    let parts: Vec<&str> = value.split_whitespace().collect();
                    let scrolls = |v: &str| matches!(v, "auto" | "scroll" | "overlay");
                    let o = |v: &str| if v == "visible" { Overflow::Visible } else if scrolls(v) { Overflow::Scroll } else { Overflow::Hidden };
                    let (x, y) = match (name.as_str(), parts.as_slice()) {
                        ("overflow", [a, b]) => (Some(*a), Some(*b)),
                        ("overflow", [a]) => (Some(*a), Some(*a)),
                        ("overflow-x", [a]) => (Some(*a), None),
                        ("overflow-y", [a]) => (None, Some(*a)),
                        _ => (None, None),
                    };
                    if let Some(x) = x {
                        c.scroll.0 = scrolls(x);
                        l.overflow.x = o(x);
                    }
                    if let Some(y) = y {
                        c.scroll.1 = scrolls(y);
                        l.overflow.y = o(y);
                    }
                    // CSS: one axis that is not visible makes the other `auto`.
                    if l.overflow.x != Overflow::Visible && l.overflow.y == Overflow::Visible {
                        l.overflow.y = Overflow::Hidden;
                    }
                    if l.overflow.y != Overflow::Visible && l.overflow.x == Overflow::Visible {
                        l.overflow.x = Overflow::Hidden;
                    }
                    c.clip = l.overflow != Point { x: Overflow::Visible, y: Overflow::Visible };
                    l.scrollbar_width = 0.0;
                }
                "grid-template-rows" => l.grid_template_rows = tracks(value, fs, viewport),
                "grid-template-columns" => l.grid_template_columns = tracks(value, fs, viewport),
                "grid-auto-rows" | "grid-auto-columns" => {
                    let t: Vec<_> = tracks(value, fs, viewport)
                        .into_iter()
                        .filter_map(|t| match t {
                            GridTemplateComponent::Single(s) => Some(s),
                            _ => None,
                        })
                        .collect();
                    if name == "grid-auto-rows" {
                        l.grid_auto_rows = t;
                    } else {
                        l.grid_auto_columns = t;
                    }
                }
                "grid-auto-flow" => {
                    l.grid_auto_flow = match value {
                        "column" => GridAutoFlow::Column,
                        "row dense" | "dense" => GridAutoFlow::RowDense,
                        "column dense" => GridAutoFlow::ColumnDense,
                        _ => GridAutoFlow::Row,
                    }
                }
                "grid-row" => l.grid_row = placement(value),
                "grid-column" => l.grid_column = placement(value),
                "grid-row-start" => l.grid_row.start = placement(value).start,
                "grid-column-start" => l.grid_column.start = placement(value).start,
                "grid-row-end" => l.grid_row.end = placement(value).start,
                "grid-column-end" => l.grid_column.end = placement(value).start,
                "border" | "border-top" | "border-right" | "border-bottom" | "border-left" | "border-inline" | "border-block" => {
                    let which: &[usize] = match name.as_str() {
                        "border-top" => &[0],
                        "border-right" => &[1],
                        "border-bottom" => &[2],
                        "border-left" => &[3],
                        "border-inline" => &[1, 3],
                        "border-block" => &[0, 2],
                        _ => &[0, 1, 2, 3],
                    };
                    let mut w = Some(3.0);
                    let mut col = text.color;
                    for part in split_values(value) {
                        if matches!(part.as_str(), "none" | "0" | "hidden") {
                            w = Some(0.0);
                        } else if let Some(v) = px(&part, fs, viewport) {
                            w = Some(v);
                        } else if let Some(cc) = color(&part, text.color) {
                            col = cc;
                        } else if part == "thin" {
                            w = Some(1.0);
                        }
                    }
                    for &s in which {
                        border_width[s] = w;
                        c.border_colors[s] = col;
                    }
                }
                "border-width" => {
                    if let Some(r) = sides(value, |v| px(v, fs, viewport)) {
                        border_width = [Some(r.top), Some(r.right), Some(r.bottom), Some(r.left)];
                    }
                }
                "border-top-width" => border_width[0] = px(value, fs, viewport),
                "border-right-width" => border_width[1] = px(value, fs, viewport),
                "border-bottom-width" => border_width[2] = px(value, fs, viewport),
                "border-left-width" => border_width[3] = px(value, fs, viewport),
                "border-color" => {
                    if let Some(r) = sides(value, |v| color(v, text.color)) {
                        c.border_colors = [r.top, r.right, r.bottom, r.left];
                    }
                }
                "border-top-color" => c.border_colors[0] = color(value, text.color).unwrap_or(c.border_colors[0]),
                "border-right-color" => c.border_colors[1] = color(value, text.color).unwrap_or(c.border_colors[1]),
                "border-bottom-color" => c.border_colors[2] = color(value, text.color).unwrap_or(c.border_colors[2]),
                "border-left-color" => c.border_colors[3] = color(value, text.color).unwrap_or(c.border_colors[3]),
                "border-style" if value == "none" => border_width = [Some(0.0); 4],
                "border-radius" => {
                    let first = split_values(value).into_iter().next().unwrap_or_default();
                    c.radius = match first.strip_suffix('%') {
                        Some(p) => p.parse::<f64>().map(|p| if p >= 50.0 { 1e5 } else { p }).unwrap_or(0.0),
                        None => px(&first, fs, viewport).unwrap_or(0.0) as f64,
                    }
                }
                "background" | "background-color" | "background-image" => {
                    if let Some(at) = value.find("linear-gradient(") {
                        c.gradient = gradient(&value[at..], text.color);
                    } else if value == "none" {
                        if name != "background-color" {
                            c.gradient = None;
                        }
                        if name != "background-image" {
                            c.background = None;
                        }
                    } else if let Some(col) = split_values(value).iter().rev().find_map(|v| color(v, text.color)) {
                        c.background = Some(col);
                        if name == "background" {
                            c.gradient = None;
                        }
                    }
                }
                "box-shadow" => c.shadow = if value == "none" { None } else { shadow(value, text.color, fs, viewport) },
                "outline" => {
                    let parts = split_values(value);
                    let w = parts.iter().find_map(|p| px(p, fs, viewport)).unwrap_or(0.0) as f64;
                    let col = parts.iter().find_map(|p| color(p, text.color)).unwrap_or(text.color);
                    c.outline = if value == "none" || w == 0.0 { None } else { Some((w, col)) };
                }
                "backdrop-filter" => c.backdrop_blur = value.contains("blur"),
                "color" => {
                    if let Some(col) = color(value, parent.color) {
                        text.color = col;
                    }
                }
                "opacity" => c.opacity = value.trim_end_matches('%').parse::<f32>().map(|o| if value.ends_with('%') { o / 100.0 } else { o }).unwrap_or(1.0),
                "font-size" => {
                    text.font_size = match value {
                        "x-small" => 10.0,
                        "small" => 13.0,
                        "medium" => 16.0,
                        "large" => 18.0,
                        "x-large" => 24.0,
                        "smaller" => parent.font_size * 0.83,
                        "larger" => parent.font_size * 1.2,
                        v => match v.strip_suffix('%') {
                            Some(p) => p.parse::<f32>().map(|p| parent.font_size * p / 100.0).unwrap_or(text.font_size),
                            None => px(v, parent.font_size, viewport).unwrap_or(text.font_size),
                        },
                    }
                }
                "font-weight" => {
                    text.font_weight = match value {
                        "bold" | "bolder" => 700.0,
                        "normal" => 400.0,
                        "lighter" => 300.0,
                        v => v.parse().unwrap_or(text.font_weight),
                    }
                }
                "font-style" => text.italic = value == "italic" || value == "oblique",
                "font-family" => {
                    if value != "inherit" {
                        text.monospace = value.contains("mono") || value.contains("Consolas") || value.contains("Menlo");
                        text.font_family = value.to_string();
                    }
                }
                "font" => {
                    // `600 14px/20px Inter, sans-serif`: the parts that are there.
                    for part in split_values(value) {
                        if let Ok(w) = part.parse::<f32>() {
                            text.font_weight = w;
                        } else if part == "bold" {
                            text.font_weight = 700.0;
                        } else if part == "italic" {
                            text.italic = true;
                        } else if let Some((s, lh)) = part.split_once('/') {
                            text.font_size = px(s, parent.font_size, viewport).unwrap_or(text.font_size);
                            text.line_height = lh.parse::<f32>().ok().map(|n| n * text.font_size).or_else(|| px(lh, text.font_size, viewport));
                        } else if let Some(s) = px(&part, parent.font_size, viewport) {
                            text.font_size = s;
                        }
                    }
                }
                "line-height" => {
                    text.line_height = match value.parse::<f32>() {
                        Ok(n) => Some(n * text.font_size),
                        Err(_) if value == "normal" => None,
                        Err(_) => match value.strip_suffix('%') {
                            Some(p) => p.parse::<f32>().ok().map(|p| p / 100.0 * text.font_size),
                            None => px(value, text.font_size, viewport),
                        },
                    }
                }
                "letter-spacing" => {
                    text.letter_spacing = match value.strip_suffix("em") {
                        Some(n) if !n.ends_with('r') => n.parse::<f32>().unwrap_or(0.0) * text.font_size,
                        _ => px(value, text.font_size, viewport).unwrap_or(0.0),
                    }
                }
                "text-align" => {
                    text.align = match value {
                        "center" => Align::Center,
                        "right" | "end" => Align::End,
                        _ => Align::Start,
                    }
                }
                "white-space" | "text-wrap" | "text-wrap-mode" => text.nowrap = matches!(value, "nowrap" | "pre"),
                "text-overflow" => c.ellipsis = value == "ellipsis",
                "text-decoration" | "text-decoration-line" => {
                    text.underline = value.contains("underline");
                    text.strike = value.contains("line-through");
                }
                "text-transform" => text.upper = value == "uppercase",
                "cursor" => {
                    text.cursor = match value {
                        "pointer" => Cursor::Pointer,
                        "text" => Cursor::Text,
                        "move" => Cursor::Move,
                        "not-allowed" => Cursor::NotAllowed,
                        "grab" | "grabbing" => Cursor::Grab,
                        "row-resize" | "ns-resize" => Cursor::ResizeRow,
                        "col-resize" | "ew-resize" => Cursor::ResizeCol,
                        _ => Cursor::Default,
                    }
                }
                "list-style" | "list-style-type" => list_style_none = value.contains("none"),
                "fill" => c.fill = Some(value.to_string()),
                "stroke" => c.stroke = Some(value.to_string()),
                _ => {}
            }
        }
    }
    for (i, w) in border_width.iter().enumerate() {
        if let Some(w) = w {
            let v = length(*w);
            match i {
                0 => c.layout.border.top = v,
                1 => c.layout.border.right = v,
                2 => c.layout.border.bottom = v,
                _ => c.layout.border.left = v,
            }
        }
    }
    if list_style_none {
        c.list_marker = false;
    }
    // A border whose color was never said takes the element's own color.
    for b in &mut c.border_colors {
        if *b == parent.color {
            *b = text.color;
        }
    }
    c.text = text;
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Inherited {
        let mut i = Inherited::default();
        let mut v = HashMap::new();
        for (k, val) in [("--rx-fg", "#000"), ("--rx-bg", "#fff"), ("--rx-border", "#eaeaea")] {
            v.insert(k.to_string(), val.to_string());
        }
        i.vars = Rc::new(v);
        i
    }

    #[test]
    fn declarations_become_layout_and_paint() {
        let c = compute(
            "div",
            &["display:flex;gap:8px 4px;padding:2px 4px;background:var(--rx-fg);color:var(--rx-bg);border:1px solid var(--rx-border);border-radius:999px;font-size:1.5rem"],
            &vars(),
            (800.0, 600.0),
        );
        assert_eq!(c.layout.display, Display::Flex);
        assert_eq!(c.layout.gap, Size { width: length(4.0), height: length(8.0) });
        assert_eq!(c.layout.padding.left, length(4.0));
        assert_eq!(c.background, Some(Color::BLACK));
        assert_eq!(c.text.color, Color::WHITE);
        assert_eq!(c.border_colors[0], Color::from_rgb8(0xea, 0xea, 0xea));
        assert_eq!(c.layout.border.top, length(1.0));
        assert_eq!(c.text.font_size, 24.0);
    }

    #[test]
    fn later_declarations_win_and_custom_properties_cascade() {
        let c = compute("p", &["--accent: #f00; color: blue", "color: var(--accent, green); border-bottom: 2px solid red"], &Inherited::default(), (800.0, 600.0));
        assert_eq!(c.text.color, Color::from_rgb8(255, 0, 0));
        assert_eq!(c.border_width(2), 2.0);
        assert_eq!(c.border_width(0), 0.0);
        assert_eq!(c.text.vars.get("--accent").map(String::as_str), Some("#f00"));
    }

    #[test]
    fn colors_read_as_css_writes_them() {
        assert_eq!(color("#f00", Color::BLACK), Some(Color::from_rgb8(255, 0, 0)));
        assert_eq!(color("rgba(127,127,127,0.5)", Color::BLACK), Some(Color::from_rgba8(127, 127, 127, 128)));
        assert_eq!(color("rgb(0 0 0 / 50%)", Color::BLACK), Some(Color::from_rgba8(0, 0, 0, 128)));
        assert_eq!(color("hsl(0, 100%, 50%)", Color::BLACK), Some(Color::from_rgb8(255, 0, 0)));
        assert_eq!(color("currentColor", Color::WHITE), Some(Color::WHITE));
    }

    #[test]
    fn grid_tracks_repeat_and_lengths_calc() {
        assert_eq!(tracks("repeat(7, 1fr) 20px", 16.0, (0.0, 0.0)).len(), 8);
        assert_eq!(px("calc(100px - 2rem)", 16.0, (0.0, 0.0)), Some(68.0));
        let g = gradient("linear-gradient(to right, #000, rgba(255,255,255,0.5) 80%)", Color::BLACK).unwrap();
        assert_eq!((g.angle, g.stops.len(), g.stops[1].0), (90.0, 2, 0.8));
    }
}

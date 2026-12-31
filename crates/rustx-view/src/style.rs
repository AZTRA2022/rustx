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
#[derive(Clone, Debug, PartialEq)]
pub struct Inherited {
    pub color: Color,
    pub font_size: f32,
    pub font_weight: f32,
    pub font_family: String,
    pub line_height: LineHeight,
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
    /// White space kept as written (`pre`, `pre-wrap`).
    pub pre: bool,
    /// `pointer-events: none`, which children inherit.
    pub no_pointer: bool,
    /// `font-variant-numeric: tabular-nums`.
    pub tabular: bool,
    pub text_shadow: Option<Shadow>,
    pub accent: Option<Color>,
    pub vars: Rc<HashMap<String, String>>,
}

/// `line-height`: a number inherits as a number, a length as a length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Normal,
    Px(f32),
    Factor(f32),
}

impl Inherited {
    pub fn line_px(&self) -> f32 {
        match self.line_height {
            LineHeight::Normal => self.font_size * 1.2,
            LineHeight::Px(p) => p,
            LineHeight::Factor(f) => f * self.font_size,
        }
    }
}

impl Default for Inherited {
    fn default() -> Self {
        Self {
            color: Color::BLACK,
            font_size: 16.0,
            font_weight: 400.0,
            font_family: "Inter, system-ui, sans-serif".into(),
            line_height: LineHeight::Normal,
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
            pre: false,
            no_pointer: false,
            tabular: false,
            text_shadow: None,
            accent: None,
            vars: Rc::new(HashMap::new()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub inset: bool,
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
#[derive(Clone, Debug, PartialEq)]
pub struct Computed {
    pub layout: Style,
    pub hidden: bool,
    pub inline: bool,
    /// An inline-level box of its own (`inline-block`, a button, a field, an
    /// image): it sits in the line beside text and other such boxes.
    pub atomic: bool,
    pub text: Inherited,
    pub background: Option<Color>,
    pub gradient: Option<Gradient>,
    /// Top, right, bottom, left.
    pub border_colors: [Color; 4],
    /// Corner radii: top left, top right, bottom right, bottom left.
    pub radii: [f64; 4],
    pub opacity: f32,
    pub z_index: i32,
    pub fixed: bool,
    pub shadows: Vec<Shadow>,
    pub border_style: BorderStyle,
    pub transform: Vec<Transform>,
    pub outline_offset: f64,
    /// `display: contents`: its children are its parent's.
    pub contents: bool,
    pub order: i32,
    pub fit: Fit,
    pub outline: Option<(f64, Color)>,
    pub scroll: (bool, bool),
    pub clip: bool,
    pub ellipsis: bool,
    pub list_marker: bool,
    pub no_pointer: bool,
    /// `backdrop-filter`, as written (`blur(8px) saturate(1.4)`).
    pub backdrop: Option<String>,
    pub fill: Option<String>,
    pub stroke: Option<String>,
}

/// `object-fit`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Fill,
    Contain,
    Cover,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
    Double,
}

/// One `transform` function; percentages are of the element's own box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    Translate {
        x: f64,
        y: f64,
        x_pct: f64,
        y_pct: f64,
    },
    Scale(f64, f64),
    Rotate(f64),
}

/// `transform: translate(-50%, 4px) scale(1.05) rotate(45deg)`.
pub fn transforms(value: &str, fs: f32, vp: (f32, f32)) -> Vec<Transform> {
    let mut out = Vec::new();
    for f in split_values(value) {
        let Some(open) = f.find('(') else { continue };
        let name = &f[..open];
        let args: Vec<String> = f[open + 1..]
            .trim_end_matches(')')
            .split(',')
            .map(|a| a.trim().to_string())
            .collect();
        let len = |a: &str| -> (f64, f64) {
            match a.strip_suffix('%') {
                Some(p) => (0.0, p.parse::<f64>().unwrap_or(0.0) / 100.0),
                None => (px(a, fs, vp).unwrap_or(0.0) as f64, 0.0),
            }
        };
        let num = |a: &str| {
            a.trim_end_matches('%')
                .parse::<f64>()
                .map(|n| if a.ends_with('%') { n / 100.0 } else { n })
                .unwrap_or(1.0)
        };
        let angle = |a: &str| -> f64 {
            if let Some(d) = a.strip_suffix("deg") {
                d.parse::<f64>().unwrap_or(0.0).to_radians()
            } else if let Some(t) = a.strip_suffix("turn") {
                t.parse::<f64>().unwrap_or(0.0) * std::f64::consts::TAU
            } else {
                a.trim_end_matches("rad").parse().unwrap_or(0.0)
            }
        };
        let a0 = args.first().map(String::as_str).unwrap_or("0");
        match name {
            "translate" | "translate3d" => {
                let (x, xp) = len(a0);
                let (y, yp) = args.get(1).map_or((0.0, 0.0), |a| len(a));
                out.push(Transform::Translate {
                    x,
                    y,
                    x_pct: xp,
                    y_pct: yp,
                });
            }
            "translateX" => {
                let (x, xp) = len(a0);
                out.push(Transform::Translate {
                    x,
                    y: 0.0,
                    x_pct: xp,
                    y_pct: 0.0,
                });
            }
            "translateY" => {
                let (y, yp) = len(a0);
                out.push(Transform::Translate {
                    x: 0.0,
                    y,
                    x_pct: 0.0,
                    y_pct: yp,
                });
            }
            "scale" => {
                let x = num(a0);
                out.push(Transform::Scale(x, args.get(1).map_or(x, |a| num(a))));
            }
            "scaleX" => out.push(Transform::Scale(num(a0), 1.0)),
            "scaleY" => out.push(Transform::Scale(1.0, num(a0))),
            "rotate" | "rotateZ" => out.push(Transform::Rotate(angle(a0))),
            _ => {}
        }
    }
    out
}

impl Computed {
    pub fn border_width(&self, side: usize) -> f64 {
        let b = &self.layout.border;
        let v = [b.top, b.right, b.bottom, b.left][side].into_raw();
        if v.tag() == taffy::CompactLength::LENGTH_TAG {
            v.value() as f64
        } else {
            0.0
        }
    }

    pub fn has_border(&self) -> bool {
        (0..4).any(|s| self.border_width(s) > 0.0)
    }
}

/// The theme's variables (`base.rs` of rustx-runtime), read before the page's sheets.
pub const THEME: &str = ":root{--rx-bg:#fff;--rx-fg:#000;--rx-muted:#666;--rx-border:#eaeaea;--rx-accent:#0070f3;--rx-danger:#c62a2f}
@media (prefers-color-scheme:dark){:root{--rx-bg:#000;--rx-fg:#fff;--rx-muted:#a1a1a1;--rx-border:#333;--rx-accent:#3291ff;--rx-danger:#ff6369}}
:root[data-rx-theme=light]{--rx-bg:#fff;--rx-fg:#000;--rx-muted:#666;--rx-border:#eaeaea;--rx-accent:#0070f3;--rx-danger:#c62a2f}
:root[data-rx-theme=dark]{--rx-bg:#000;--rx-fg:#fff;--rx-muted:#a1a1a1;--rx-border:#333;--rx-accent:#3291ff;--rx-danger:#ff6369}
button:disabled{opacity:.5}";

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
        let got = vars
            .get(name.trim())
            .cloned()
            .unwrap_or_else(|| fallback.trim().to_string());
        out.replace_range(at..=end, &got);
    }
    out
}

/// CSS's named colors.
const NAMED: &str = "aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4 black 000000 blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 brown a52a2a burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b darkgray a9a9a9 darkgreen 006400 darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f darkorange ff8c00 darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ghostwhite f8f8ff gold ffd700 goldenrod daa520 gray 808080 green 008000 greenyellow adff2f grey 808080 honeydew f0fff0 hotpink ff69b4 indianred cd5c5c indigo 4b0082 ivory fffff0 khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080 lightcyan e0ffff lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00 limegreen 32cd32 linen faf0e6 magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc mediumvioletred c71585 midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000 olivedrab 6b8e23 orange ffa500 orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 purple 800080 rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 seagreen 2e8b57 seashell fff5ee sienna a0522d silver c0c0c0 skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 turquoise 40e0d0 violet ee82ee wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 yellowgreen 9acd32";

fn named(v: &str) -> Option<Color> {
    let mut words = NAMED.split(' ');
    while let (Some(name), Some(hex)) = (words.next(), words.next()) {
        if name == v {
            let n = u32::from_str_radix(hex, 16).ok()?;
            return Some(Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8));
        }
    }
    None
}

/// Oklab to sRGB, as CSS Color 4 converts it.
fn oklab(l: f32, a: f32, b: f32, alpha: f32) -> Color {
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    let gamma = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.003_130_8 {
            12.92 * x
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };
    let c = |x: f32| (gamma(x) * 255.0).round() as u8;
    Color::from_rgba8(
        c(r),
        c(g),
        c(bl),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// `color-mix(in oklab, red 40%, transparent)`: mixed in premultiplied sRGB.
fn color_mix(args: &str, current: Color) -> Option<Color> {
    let parts: Vec<&str> = split_commas(args);
    let (_space, one, two) = match parts.as_slice() {
        [s, a, b] => (s.trim(), a.trim(), b.trim()),
        _ => return None,
    };
    let read = |p: &str| -> Option<(Color, Option<f32>)> {
        let vals = split_values(p);
        let col = color(vals.first()?, current)?;
        let pct = vals
            .get(1)
            .and_then(|v| v.strip_suffix('%'))
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| v / 100.0);
        Some((col, pct))
    };
    let (c1, p1) = read(one)?;
    let (c2, p2) = read(two)?;
    let (w1, w2) = match (p1, p2) {
        (Some(a), Some(b)) => (a, b),
        (Some(a), None) => (a, 1.0 - a),
        (None, Some(b)) => (1.0 - b, b),
        (None, None) => (0.5, 0.5),
    };
    let total = (w1 + w2).max(1e-6);
    let (w1, w2) = (w1 / total, w2 / total);
    let [r1, g1, b1, a1] = c1.components;
    let [r2, g2, b2, a2] = c2.components;
    let a = a1 * w1 + a2 * w2;
    if a <= 0.0 {
        return Some(Color::TRANSPARENT);
    }
    let mix = |x1: f32, x2: f32| (x1 * a1 * w1 + x2 * a2 * w2) / a;
    Some(Color::new([
        mix(r1, r2),
        mix(g1, g2),
        mix(b1, b2),
        a * (w1 + w2).min(1.0),
    ]))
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
                (
                    one(0)?,
                    one(1)?,
                    one(2)?,
                    if hex.len() == 4 { one(3)? } else { 255 },
                )
            }
            6 | 8 => (
                digit(0, 2)?,
                digit(2, 2)?,
                digit(4, 2)?,
                if hex.len() == 8 { digit(6, 2)? } else { 255 },
            ),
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
                p.trim_end_matches('%')
                    .trim_end_matches("deg")
                    .parse()
                    .ok()
                    .map(|n| (n, pct))
            })
            .collect()
    };
    let alpha = |a: Option<&(f32, bool)>| {
        a.map_or(1.0, |(n, pct)| if *pct { n / 100.0 } else { *n })
            .clamp(0.0, 1.0)
    };
    if let Some(a) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")) {
        let p = args(a);
        let ch = |i: usize| p.get(i).map(|(n, pct)| if *pct { n * 2.55 } else { *n });
        return Some(Color::from_rgba8(
            ch(0)?.clamp(0.0, 255.0) as u8,
            ch(1)?.clamp(0.0, 255.0) as u8,
            ch(2)?.clamp(0.0, 255.0) as u8,
            (alpha(p.get(3)) * 255.0).round() as u8,
        ));
    }
    if let Some(inner) = v
        .strip_prefix("color-mix(")
        .and_then(|x| x.strip_suffix(')'))
    {
        return color_mix(inner, current);
    }
    if let Some(a) = v
        .strip_prefix("oklch(")
        .or_else(|| v.strip_prefix("oklab("))
    {
        let p = args(a);
        let l = p
            .first()
            .map(|(n, pct)| if *pct { n / 100.0 } else { *n })?;
        let alpha = alpha(p.get(3));
        if v.starts_with("oklab(") {
            let pick = |i: usize| {
                p.get(i)
                    .map(|(n, pct)| if *pct { n / 100.0 * 0.4 } else { *n })
            };
            return Some(oklab(l, pick(1)?, pick(2)?, alpha));
        }
        let c = p
            .get(1)
            .map(|(n, pct)| if *pct { n / 100.0 * 0.4 } else { *n })?;
        let h = p.get(2).map_or(0.0, |(n, _)| *n).to_radians();
        return Some(oklab(l, c * h.cos(), c * h.sin(), alpha));
    }
    if let Some(a) = v.strip_prefix("hsla(").or_else(|| v.strip_prefix("hsl(")) {
        let p = args(a);
        let (h, s, l) = (
            p.first()?.0 / 360.0,
            p.get(1)?.0 / 100.0,
            p.get(2)?.0 / 100.0,
        );
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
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
        return Some(Color::from_rgba8(
            c(f(h + 1.0 / 3.0)),
            c(f(h)),
            c(f(h - 1.0 / 3.0)),
            (alpha(p.get(3)) * 255.0).round() as u8,
        ));
    }
    named(&v)
}

/// A length in px: `12px`, `1.5rem`, `2em`, `50vh`, `calc(100px - 1rem)`.
pub fn px(value: &str, font_size: f32, viewport: (f32, f32)) -> Option<f32> {
    let v = value.trim();
    let num = |s: &str| s.trim().parse::<f32>().ok();
    if let Some(inner) = v.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')) {
        return calc(inner.trim(), font_size, viewport);
    }
    for (name, pick) in [("min(", 0), ("max(", 1), ("clamp(", 2)] {
        if let Some(inner) = v.strip_prefix(name).and_then(|s| s.strip_suffix(')')) {
            let vals: Vec<f32> = split_commas(inner)
                .iter()
                .map(|a| px(a, font_size, viewport))
                .collect::<Option<_>>()?;
            return match (pick, vals.as_slice()) {
                (0, _) => vals.iter().copied().reduce(f32::min),
                (1, _) => vals.iter().copied().reduce(f32::max),
                (_, [lo, mid, hi]) => Some(mid.max(*lo).min(*hi)),
                _ => None,
            };
        }
    }
    if let Some(n) = v.strip_suffix("rem") {
        return num(n).map(|n| n * ROOT_FONT.with(std::cell::Cell::get));
    }
    if let Some(n) = v.strip_suffix("px") {
        return num(n);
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

thread_local! {
    /// The root element's font size: what `rem` is.
    pub static ROOT_FONT: std::cell::Cell<f32> = const { std::cell::Cell::new(16.0) };
}

/// `a + b - c`, `a * n`, `a / n` of absolute lengths.
fn calc(inner: &str, fs: f32, vp: (f32, f32)) -> Option<f32> {
    let tokens = split_values(inner);
    let one = |t: &str| -> Option<f32> {
        match t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
            Some(group) => calc(group, fs, vp),
            None => px(t, fs, vp),
        }
    };
    let mut total = one(tokens.first()?)?;
    let mut i = 1;
    while i + 1 < tokens.len() {
        let rhs = tokens[i + 1].as_str();
        match tokens[i].as_str() {
            "+" => total += one(rhs)?,
            "-" => total -= one(rhs)?,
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
        return p
            .trim()
            .parse::<f32>()
            .ok()
            .map(|p| LengthPercentageAuto::percent(p / 100.0));
    }
    px(v, fs, vp).map(LengthPercentageAuto::length)
}

fn lp(value: &str, fs: f32, vp: (f32, f32)) -> Option<LengthPercentage> {
    let v = value.trim();
    if let Some(p) = v.strip_suffix('%') {
        return p
            .trim()
            .parse::<f32>()
            .ok()
            .map(|p| LengthPercentage::percent(p / 100.0));
    }
    px(v, fs, vp).map(LengthPercentage::length)
}

fn dim(value: &str, fs: f32, vp: (f32, f32)) -> Option<Dimension> {
    let v = value.trim();
    if matches!(v, "auto" | "fit-content" | "max-content" | "min-content") {
        return Some(Dimension::auto());
    }
    if let Some(p) = v.strip_suffix('%') {
        return p
            .trim()
            .parse::<f32>()
            .ok()
            .map(|p| Dimension::percent(p / 100.0));
    }
    px(v, fs, vp).map(Dimension::length)
}

/// `a b c d` as CSS's top, right, bottom, left.
fn sides<T: Copy>(value: &str, one: impl Fn(&str) -> Option<T>) -> Option<Rect<T>> {
    let v: Vec<T> = split_values(value)
        .iter()
        .map(|s| one(s))
        .collect::<Option<_>>()?;
    let (t, r, b, l) = match v.as_slice() {
        [a] => (*a, *a, *a, *a),
        [a, b] => (*a, *b, *a, *b),
        [a, b, c] => (*a, *b, *c, *b),
        [a, b, c, d] => (*a, *b, *c, *d),
        _ => return None,
    };
    Some(Rect {
        left: l,
        right: r,
        top: t,
        bottom: b,
    })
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
        if let Some(args) = part
            .strip_prefix("repeat(")
            .and_then(|s| s.strip_suffix(')'))
        {
            if let Some((n, t)) = args.split_once(',')
                && let Ok(n) = n.trim().parse::<usize>()
            {
                let one: Vec<_> = split_values(t)
                    .iter()
                    .filter_map(|x| track(x, fs, vp))
                    .collect();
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
            return n
                .trim()
                .parse::<u16>()
                .map(span)
                .unwrap_or(GridPlacement::Auto);
        }
        s.parse::<i16>().map(line).unwrap_or(GridPlacement::Auto)
    };
    match value.split_once('/') {
        Some((a, b)) => Line {
            start: parse(a),
            end: parse(b),
        },
        None => Line {
            start: parse(value),
            end: GridPlacement::Auto,
        },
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
            let at = vals
                .get(1)
                .and_then(|v| v.strip_suffix('%'))
                .and_then(|v| v.parse::<f32>().ok())
                .map(|v| v / 100.0);
            Some((at, c))
        })
        .collect();
    if raw.len() < 2 {
        return None;
    }
    let n = raw.len() - 1;
    let stops = raw
        .iter()
        .enumerate()
        .map(|(i, (at, c))| (at.unwrap_or(i as f32 / n as f32), *c))
        .collect();
    Some(Gradient { angle, stops })
}

/// A `box-shadow` or `text-shadow` list, inset ones included.
fn shadows(value: &str, current: Color, fs: f32, vp: (f32, f32)) -> Vec<Shadow> {
    let mut out = Vec::new();
    for one in split_commas(value) {
        let mut lens = Vec::new();
        let mut col = Color::from_rgba8(0, 0, 0, 64);
        let mut inset = false;
        for v in split_values(one) {
            if v == "inset" {
                inset = true;
            } else if let Some(l) = px(&v, fs, vp) {
                lens.push(l as f64);
            } else if let Some(c) = color(&v, current) {
                col = c;
            }
        }
        if lens.len() >= 2 && col.components[3] > 0.0 {
            out.push(Shadow {
                inset,
                x: lens[0],
                y: lens[1],
                blur: *lens.get(2).unwrap_or(&0.0),
                spread: *lens.get(3).unwrap_or(&0.0),
                color: col,
            });
        }
    }
    out
}

/// The elements whose content flows as text.
/// Elements a browser lays out as inline blocks by default.
pub const ATOMIC: &[&str] = &[
    "button", "input", "select", "textarea", "img", "svg", "canvas", "video", "progress", "meter",
];

pub const INLINE: &[&str] = &[
    "span", "a", "code", "b", "strong", "em", "i", "small", "label", "kbd", "abbr", "u", "s",
    "sub", "sup", "mark", "time", "q", "cite", "del", "samp",
];

/// An element's style: its tag's defaults, then `declarations` in cascade
/// order (matched rules by specificity, then the `style` attribute).
pub fn compute(
    tag: &str,
    declarations: &[&str],
    parent: &Inherited,
    viewport: (f32, f32),
) -> Computed {
    let mut text = parent.clone();
    let mut c = Computed {
        // CSS's initial `box-sizing` is `content-box` (Taffy's is the other).
        layout: Style {
            display: Display::Block,
            box_sizing: BoxSizing::ContentBox,
            ..Default::default()
        },
        hidden: matches!(
            tag,
            "head" | "script" | "style" | "title" | "meta" | "link" | "template" | "noscript"
        ),
        inline: INLINE.contains(&tag),
        atomic: ATOMIC.contains(&tag),
        text: parent.clone(),
        background: None,
        gradient: None,
        border_colors: [parent.color; 4],
        radii: [0.0; 4],
        opacity: 1.0,
        z_index: 0,
        fixed: false,
        shadows: Vec::new(),
        border_style: BorderStyle::Solid,
        transform: Vec::new(),
        outline_offset: 0.0,
        contents: false,
        order: 0,
        fit: Fit::Fill,
        outline: None,
        scroll: (false, false),
        clip: false,
        ellipsis: false,
        list_marker: tag == "li",
        no_pointer: false,
        backdrop: None,
        fill: None,
        stroke: None,
    };
    let px1 = length(1.0);
    let edge = |v: f32| Rect {
        left: zero(),
        right: zero(),
        top: length(v),
        bottom: length(v),
    };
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
        "code" | "kbd" | "samp" => text.monospace = true,
        "pre" => {
            text.monospace = true;
            text.pre = true;
            text.nowrap = true;
            c.layout.margin = edge(text.font_size);
        }
        "a" => text.cursor = Cursor::Pointer,
        "button" | "select" => {
            c.layout.padding = Rect {
                left: length(6.0),
                right: length(6.0),
                top: px1,
                bottom: px1,
            };
            c.layout.border = Rect {
                left: length(2.0),
                right: length(2.0),
                top: length(2.0),
                bottom: length(2.0),
            };
            c.background = Some(Color::from_rgb8(0xef, 0xef, 0xef));
            c.border_colors = [Color::from_rgb8(0x76, 0x76, 0x76); 4];
            // The user agent's `buttontext`, on its light face; and the
            // border box, as Chromium's user-agent sheet sizes a button.
            text.color = Color::BLACK;
            c.layout.box_sizing = BoxSizing::BorderBox;
            text.font_size = 13.3333;
            text.font_weight = 400.0;
            text.align = Align::Center;
            text.cursor = Cursor::Default;
            c.inline = false;
            c.layout.display = Display::Flex;
            c.layout.justify_content = JustifyContent::CENTER;
            c.layout.align_items = AlignItems::CENTER;
        }
        "input" | "textarea" => {
            c.layout.padding = Rect {
                left: length(2.0),
                right: length(2.0),
                top: px1,
                bottom: px1,
            };
            c.layout.border = Rect {
                left: length(2.0),
                right: length(2.0),
                top: length(2.0),
                bottom: length(2.0),
            };
            c.background = Some(Color::WHITE);
            c.border_colors = [Color::from_rgb8(0x76, 0x76, 0x76); 4];
            text.color = Color::BLACK;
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
            // The default sizes above are of the whole field.
            c.layout.box_sizing = BoxSizing::BorderBox;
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
                vars.get_or_insert_with(|| (*parent.vars).clone())
                    .insert(name.trim().to_string(), value.trim().to_string());
            }
        }
    }
    if let Some(v) = vars {
        text.vars = Rc::new(v);
    }
    let vars = text.vars.clone();
    let mut border_width: [Option<f32>; 4] = [None; 4];
    let mut list_style_none = false;
    // A button's centering is the user agent's: an author `display` that
    // names its own layout starts from the defaults, as browsers do.
    let ua_centered = matches!(tag, "button" | "select");
    let author_aligned = declarations.iter().flat_map(|d| d.split(';')).any(|d| {
        d.split_once(':').is_some_and(|(n, _)| {
            matches!(
                n.trim(),
                "align-items" | "justify-content" | "place-items" | "place-content"
            )
        })
    });
    // Font size first: an `em` beside it, in the same rule, is of it.
    let size_first = declarations.iter().flat_map(|d| d.split(';')).filter(|d| {
        d.split_once(':')
            .is_some_and(|(n, _)| matches!(n.trim(), "font-size" | "font"))
    });
    let rest = declarations.iter().flat_map(|d| d.split(';')).filter(|d| {
        !d.split_once(':')
            .is_some_and(|(n, _)| matches!(n.trim(), "font-size" | "font"))
    });
    for decl in size_first.chain(rest) {
        {
            let Some((name, value)) = decl.split_once(':') else {
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            if name.starts_with("--") {
                continue;
            }
            let value = substitute(value.trim(), &vars);
            let value = value.trim_end_matches("!important").trim();
            // `inherit`, `initial`, `unset`: the parent's value or the default.
            if matches!(
                value,
                "inherit" | "initial" | "unset" | "revert" | "revert-layer"
            ) {
                let from = if value == "initial" {
                    Inherited::default()
                } else {
                    parent.clone()
                };
                let inherits = value == "inherit"
                    || (value != "initial"
                        && !matches!(
                            name.as_str(),
                            "background" | "background-color" | "border" | "margin" | "padding"
                        ));
                if inherits {
                    match name.as_str() {
                        "font" => {
                            text.font_size = from.font_size;
                            text.font_weight = from.font_weight;
                            text.font_family = from.font_family.clone();
                            text.line_height = from.line_height;
                            text.italic = from.italic;
                            text.monospace = from.monospace;
                        }
                        "font-size" => text.font_size = from.font_size,
                        "font-weight" => text.font_weight = from.font_weight,
                        "font-family" => {
                            text.font_family = from.font_family.clone();
                            text.monospace = from.monospace;
                        }
                        "font-style" => text.italic = from.italic,
                        "line-height" => text.line_height = from.line_height,
                        "letter-spacing" => text.letter_spacing = from.letter_spacing,
                        "color" => text.color = from.color,
                        "text-align" => text.align = from.align,
                        "white-space" => {
                            text.nowrap = from.nowrap;
                            text.pre = from.pre;
                        }
                        "cursor" => text.cursor = from.cursor,
                        "text-transform" => text.upper = from.upper,
                        _ => {}
                    }
                }
                continue;
            }
            let fs = text.font_size;
            let l = &mut c.layout;
            match name.as_str() {
                "display" => match value {
                    "none" => c.hidden = true,
                    "flex" | "inline-flex" => {
                        if ua_centered && !author_aligned {
                            l.justify_content = <Style>::default().justify_content;
                            l.align_items = <Style>::default().align_items;
                        }
                        l.display = Display::Flex;
                        c.inline = false;
                        c.atomic = value == "inline-flex";
                        c.hidden = false;
                    }
                    "grid" | "inline-grid" => {
                        if ua_centered && !author_aligned {
                            l.justify_content = <Style>::default().justify_content;
                            l.align_items = <Style>::default().align_items;
                        }
                        l.display = Display::Grid;
                        c.inline = false;
                        c.atomic = value == "inline-grid";
                        c.hidden = false;
                    }
                    "block" | "inline-block" | "list-item" | "flow-root" | "table"
                    | "table-row" | "table-cell" | "table-row-group" | "table-header-group" => {
                        l.display = Display::Block;
                        c.inline = false;
                        c.atomic = value == "inline-block";
                        c.hidden = false;
                    }
                    "inline" => {
                        c.inline = true;
                        c.hidden = false;
                    }
                    "contents" => {
                        c.contents = true;
                        c.hidden = false;
                    }
                    _ => {}
                },
                "visibility" => text.invisible = value == "hidden" || value == "collapse",
                "pointer-events" => text.no_pointer = value == "none",
                "flex-direction" => {
                    l.flex_direction = match value {
                        "column" => FlexDirection::Column,
                        "row-reverse" => FlexDirection::RowReverse,
                        "column-reverse" => FlexDirection::ColumnReverse,
                        _ => FlexDirection::Row,
                    }
                }
                "flex-wrap" => {
                    l.flex_wrap = if value == "wrap" {
                        FlexWrap::Wrap
                    } else {
                        FlexWrap::NoWrap
                    }
                }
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
                                Err(_) => {
                                    l.flex_basis = dim(s, fs, viewport).unwrap_or(Dimension::auto())
                                }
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
                "justify-content" => {
                    l.justify_content = justify(value).unwrap_or(l.justify_content)
                }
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
                    if let (Some(r), Some(cg)) = (
                        parts.first().and_then(|p| lp(p, fs, viewport)),
                        parts.last().and_then(|p| lp(p, fs, viewport)),
                    ) {
                        l.gap = Size {
                            width: cg,
                            height: r,
                        };
                    }
                }
                "row-gap" => l.gap.height = lp(value, fs, viewport).unwrap_or(l.gap.height),
                "column-gap" => l.gap.width = lp(value, fs, viewport).unwrap_or(l.gap.width),
                "width" => l.size.width = dim(value, fs, viewport).unwrap_or(l.size.width),
                "height" => l.size.height = dim(value, fs, viewport).unwrap_or(l.size.height),
                "min-width" => {
                    l.min_size.width = lpa(value, fs, viewport).unwrap_or(l.min_size.width)
                }
                "min-height" => {
                    l.min_size.height = lpa(value, fs, viewport).unwrap_or(l.min_size.height)
                }
                "max-width" => {
                    l.max_size.width = if value == "none" {
                        LengthPercentageAuto::auto()
                    } else {
                        lpa(value, fs, viewport).unwrap_or(l.max_size.width)
                    }
                }
                "max-height" => {
                    l.max_size.height = if value == "none" {
                        LengthPercentageAuto::auto()
                    } else {
                        lpa(value, fs, viewport).unwrap_or(l.max_size.height)
                    }
                }
                "aspect-ratio" => {
                    l.aspect_ratio = match value.split_once('/') {
                        Some((a, b)) => a
                            .trim()
                            .parse::<f32>()
                            .ok()
                            .zip(b.trim().parse::<f32>().ok())
                            .map(|(a, b)| a / b),
                        None => value.parse().ok(),
                    }
                }
                "padding" => {
                    if let Some(r) = sides(value, |v| lp(v, fs, viewport)) {
                        l.padding = r;
                    }
                }
                "padding-left" | "padding-inline-start" => {
                    l.padding.left = lp(value, fs, viewport).unwrap_or(l.padding.left)
                }
                "padding-right" | "padding-inline-end" => {
                    l.padding.right = lp(value, fs, viewport).unwrap_or(l.padding.right)
                }
                "padding-top" | "padding-block-start" => {
                    l.padding.top = lp(value, fs, viewport).unwrap_or(l.padding.top)
                }
                "padding-bottom" | "padding-block-end" => {
                    l.padding.bottom = lp(value, fs, viewport).unwrap_or(l.padding.bottom)
                }
                "padding-inline" | "padding-block" => {
                    let parts = split_values(value);
                    if let (Some(a), Some(b)) = (
                        parts.first().and_then(|p| lp(p, fs, viewport)),
                        parts.last().and_then(|p| lp(p, fs, viewport)),
                    ) {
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
                "margin-left" | "margin-inline-start" => {
                    l.margin.left = lpa(value, fs, viewport).unwrap_or(l.margin.left)
                }
                "margin-right" | "margin-inline-end" => {
                    l.margin.right = lpa(value, fs, viewport).unwrap_or(l.margin.right)
                }
                "margin-top" | "margin-block-start" => {
                    l.margin.top = lpa(value, fs, viewport).unwrap_or(l.margin.top)
                }
                "margin-bottom" | "margin-block-end" => {
                    l.margin.bottom = lpa(value, fs, viewport).unwrap_or(l.margin.bottom)
                }
                "margin-inline" | "margin-block" => {
                    let parts = split_values(value);
                    if let (Some(a), Some(b)) = (
                        parts.first().and_then(|p| lpa(p, fs, viewport)),
                        parts.last().and_then(|p| lpa(p, fs, viewport)),
                    ) {
                        if name == "margin-inline" {
                            (l.margin.left, l.margin.right) = (a, b);
                        } else {
                            (l.margin.top, l.margin.bottom) = (a, b);
                        }
                    }
                }
                "box-sizing" => {
                    l.box_sizing = if value == "content-box" {
                        BoxSizing::ContentBox
                    } else {
                        BoxSizing::BorderBox
                    }
                }
                "position" => {
                    c.fixed = value == "fixed";
                    l.position = if matches!(value, "absolute" | "fixed") {
                        Position::Absolute
                    } else {
                        Position::Relative
                    };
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
                    let o = |v: &str| {
                        if v == "visible" {
                            Overflow::Visible
                        } else if scrolls(v) {
                            Overflow::Scroll
                        } else {
                            Overflow::Hidden
                        }
                    };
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
                    c.clip = l.overflow
                        != Point {
                            x: Overflow::Visible,
                            y: Overflow::Visible,
                        };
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
                "border" | "border-top" | "border-right" | "border-bottom" | "border-left"
                | "border-inline" | "border-block" => {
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
                        } else if part == "dashed" {
                            c.border_style = BorderStyle::Dashed;
                        } else if part == "dotted" {
                            c.border_style = BorderStyle::Dotted;
                        } else if part == "double" {
                            c.border_style = BorderStyle::Double;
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
                "border-top-color" => {
                    c.border_colors[0] = color(value, text.color).unwrap_or(c.border_colors[0])
                }
                "border-right-color" => {
                    c.border_colors[1] = color(value, text.color).unwrap_or(c.border_colors[1])
                }
                "border-bottom-color" => {
                    c.border_colors[2] = color(value, text.color).unwrap_or(c.border_colors[2])
                }
                "border-left-color" => {
                    c.border_colors[3] = color(value, text.color).unwrap_or(c.border_colors[3])
                }
                "border-style" => match value.split_whitespace().next().unwrap_or("") {
                    "none" | "hidden" => border_width = [Some(0.0); 4],
                    "dashed" => c.border_style = BorderStyle::Dashed,
                    "dotted" => c.border_style = BorderStyle::Dotted,
                    "double" => c.border_style = BorderStyle::Double,
                    _ => c.border_style = BorderStyle::Solid,
                },
                "border-radius" => {
                    let radius = |v: &str| -> f64 {
                        match v.strip_suffix('%') {
                            Some(p) => p
                                .parse::<f64>()
                                .map(|p| if p >= 50.0 { 1e5 } else { p })
                                .unwrap_or(0.0),
                            None => px(v, fs, viewport).unwrap_or(0.0) as f64,
                        }
                    };
                    // `a b c d / e f`: the horizontal radii; elliptical corners are drawn round.
                    let horizontal = value.split('/').next().unwrap_or("");
                    let v: Vec<f64> = split_values(horizontal).iter().map(|x| radius(x)).collect();
                    c.radii = match v.as_slice() {
                        [a] => [*a; 4],
                        [a, b] => [*a, *b, *a, *b],
                        [a, b, cc] => [*a, *b, *cc, *b],
                        [a, b, cc, d, ..] => [*a, *b, *cc, *d],
                        _ => c.radii,
                    };
                }
                "border-top-left-radius"
                | "border-top-right-radius"
                | "border-bottom-right-radius"
                | "border-bottom-left-radius" => {
                    let first = split_values(value).into_iter().next().unwrap_or_default();
                    let r = match first.strip_suffix('%') {
                        Some(p) => p
                            .parse::<f64>()
                            .map(|p| if p >= 50.0 { 1e5 } else { p })
                            .unwrap_or(0.0),
                        None => px(&first, fs, viewport).unwrap_or(0.0) as f64,
                    };
                    let i = match name.as_str() {
                        "border-top-left-radius" => 0,
                        "border-top-right-radius" => 1,
                        "border-bottom-right-radius" => 2,
                        _ => 3,
                    };
                    c.radii[i] = r;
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
                    } else if let Some(col) = split_values(value)
                        .iter()
                        .rev()
                        .find_map(|v| color(v, text.color))
                    {
                        c.background = Some(col);
                        if name == "background" {
                            c.gradient = None;
                        }
                    }
                }
                "box-shadow" => c.shadows = shadows(value, text.color, fs, viewport),
                "text-shadow" => {
                    text.text_shadow = shadows(value, text.color, fs, viewport).into_iter().next()
                }
                "transform" => {
                    c.transform = if value == "none" {
                        Vec::new()
                    } else {
                        transforms(value, fs, viewport)
                    }
                }
                "translate" => {
                    let parts = split_values(value);
                    let t = format!(
                        "translate({}, {})",
                        parts.first().map_or("0", String::as_str),
                        parts.get(1).map_or("0", String::as_str)
                    );
                    c.transform.splice(0..0, transforms(&t, fs, viewport));
                }
                "scale" => {
                    let parts = split_values(value);
                    let t = format!(
                        "scale({}, {})",
                        parts.first().map_or("1", String::as_str),
                        parts.get(1).or(parts.first()).map_or("1", String::as_str)
                    );
                    c.transform.extend(transforms(&t, fs, viewport));
                }
                "rotate" => {
                    c.transform
                        .extend(transforms(&format!("rotate({value})"), fs, viewport))
                }
                "outline-offset" => {
                    c.outline_offset = px(value, fs, viewport).unwrap_or(0.0) as f64
                }
                "order" => c.order = value.parse().unwrap_or(0),
                "object-fit" => {
                    c.fit = match value {
                        "cover" => Fit::Cover,
                        "contain" | "scale-down" => Fit::Contain,
                        _ => Fit::Fill,
                    }
                }
                "font-variant-numeric" => text.tabular = value.contains("tabular-nums"),
                "accent-color" => text.accent = color(value, text.color),
                "outline" => {
                    let parts = split_values(value);
                    let w = parts
                        .iter()
                        .find_map(|p| px(p, fs, viewport))
                        .unwrap_or(0.0) as f64;
                    let col = parts
                        .iter()
                        .find_map(|p| color(p, text.color))
                        .unwrap_or(text.color);
                    c.outline = if value == "none" || w == 0.0 {
                        None
                    } else {
                        Some((w, col))
                    };
                }
                "backdrop-filter" => {
                    c.backdrop = (value != "none" && !value.is_empty()).then(|| value.to_string())
                }
                "color" => {
                    if let Some(col) = color(value, parent.color) {
                        text.color = col;
                    }
                }
                "opacity" => {
                    c.opacity = value
                        .trim_end_matches('%')
                        .parse::<f32>()
                        .map(|o| if value.ends_with('%') { o / 100.0 } else { o })
                        .unwrap_or(1.0)
                }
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
                            Some(p) => p
                                .parse::<f32>()
                                .map(|p| parent.font_size * p / 100.0)
                                .unwrap_or(text.font_size),
                            None => px(v, parent.font_size, viewport).unwrap_or(text.font_size),
                        },
                    }
                }
                "font-weight" => {
                    text.font_weight = match value {
                        "bold" => 700.0,
                        "normal" => 400.0,
                        "bolder" => {
                            if parent.font_weight < 350.0 {
                                400.0
                            } else if parent.font_weight < 550.0 {
                                700.0
                            } else {
                                900.0
                            }
                        }
                        "lighter" => {
                            if parent.font_weight < 550.0 {
                                100.0
                            } else if parent.font_weight < 750.0 {
                                400.0
                            } else {
                                700.0
                            }
                        }
                        v => v.parse().unwrap_or(text.font_weight),
                    }
                }
                "font-style" => text.italic = value == "italic" || value == "oblique",
                "font-family" => {
                    if value != "inherit" {
                        text.monospace = value.contains("mono")
                            || value.contains("Consolas")
                            || value.contains("Menlo");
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
                            text.font_size =
                                px(s, parent.font_size, viewport).unwrap_or(text.font_size);
                            text.line_height = match lh.parse::<f32>() {
                                Ok(n) => LineHeight::Factor(n),
                                Err(_) => px(lh, text.font_size, viewport)
                                    .map_or(LineHeight::Normal, LineHeight::Px),
                            };
                        } else if let Some(s) = px(&part, parent.font_size, viewport) {
                            text.font_size = s;
                        }
                    }
                }
                "line-height" => {
                    text.line_height = match value.parse::<f32>() {
                        Ok(n) => LineHeight::Factor(n),
                        Err(_) if value == "normal" => LineHeight::Normal,
                        // A percentage or a length is fixed here, and inherits as a length.
                        Err(_) => match value.strip_suffix('%') {
                            Some(p) => p.parse::<f32>().map_or(LineHeight::Normal, |p| {
                                LineHeight::Px(p / 100.0 * text.font_size)
                            }),
                            None => px(value, text.font_size, viewport)
                                .map_or(text.line_height, LineHeight::Px),
                        },
                    }
                }
                "letter-spacing" => {
                    text.letter_spacing = match value.strip_suffix("em") {
                        Some(n) if !n.ends_with('r') => {
                            n.parse::<f32>().unwrap_or(0.0) * text.font_size
                        }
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
                "white-space" | "text-wrap-mode" => {
                    text.nowrap = matches!(value, "nowrap" | "pre");
                    text.pre = matches!(value, "pre" | "pre-wrap" | "pre-line" | "break-spaces");
                }
                "text-wrap" => text.nowrap = value == "nowrap",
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
    // A button lines its content up by `text-align`, as browsers do: the
    // user agent centers it, `text-align: left` moves it left.
    let author_display = declarations.iter().flat_map(|d| d.split(';')).any(|d| {
        d.split_once(':')
            .is_some_and(|(n, _)| n.trim() == "display")
    });
    if ua_centered && !author_display && !author_aligned {
        c.layout.justify_content = match text.align {
            Align::Center => JustifyContent::CENTER,
            Align::End => JustifyContent::FLEX_END,
            Align::Start => JustifyContent::FLEX_START,
        };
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
        for (k, val) in [
            ("--rx-fg", "#000"),
            ("--rx-bg", "#fff"),
            ("--rx-border", "#eaeaea"),
        ] {
            v.insert(k.to_string(), val.to_string());
        }
        i.vars = Rc::new(v);
        i
    }

    #[test]
    fn declarations_become_layout_and_paint() {
        let c = compute(
            "div",
            &[
                "display:flex;gap:8px 4px;padding:2px 4px;background:var(--rx-fg);color:var(--rx-bg);border:1px solid var(--rx-border);border-radius:999px;font-size:1.5rem",
            ],
            &vars(),
            (800.0, 600.0),
        );
        assert_eq!(c.layout.display, Display::Flex);
        assert_eq!(
            c.layout.gap,
            Size {
                width: length(4.0),
                height: length(8.0)
            }
        );
        assert_eq!(c.layout.padding.left, length(4.0));
        assert_eq!(c.background, Some(Color::BLACK));
        assert_eq!(c.text.color, Color::WHITE);
        assert_eq!(c.border_colors[0], Color::from_rgb8(0xea, 0xea, 0xea));
        assert_eq!(c.layout.border.top, length(1.0));
        assert_eq!(c.text.font_size, 24.0);
    }

    #[test]
    fn later_declarations_win_and_custom_properties_cascade() {
        let c = compute(
            "p",
            &[
                "--accent: #f00; color: blue",
                "color: var(--accent, green); border-bottom: 2px solid red",
            ],
            &Inherited::default(),
            (800.0, 600.0),
        );
        assert_eq!(c.text.color, Color::from_rgb8(255, 0, 0));
        assert_eq!(c.border_width(2), 2.0);
        assert_eq!(c.border_width(0), 0.0);
        assert_eq!(
            c.text.vars.get("--accent").map(String::as_str),
            Some("#f00")
        );
    }

    #[test]
    fn colors_read_as_css_writes_them() {
        assert_eq!(
            color("#f00", Color::BLACK),
            Some(Color::from_rgb8(255, 0, 0))
        );
        assert_eq!(
            color("rgba(127,127,127,0.5)", Color::BLACK),
            Some(Color::from_rgba8(127, 127, 127, 128))
        );
        assert_eq!(
            color("rgb(0 0 0 / 50%)", Color::BLACK),
            Some(Color::from_rgba8(0, 0, 0, 128))
        );
        assert_eq!(
            color("hsl(0, 100%, 50%)", Color::BLACK),
            Some(Color::from_rgb8(255, 0, 0))
        );
        assert_eq!(color("currentColor", Color::WHITE), Some(Color::WHITE));
    }

    #[test]
    fn modern_colors_and_length_functions_read() {
        let black = Color::BLACK;
        assert_eq!(
            color("oklch(0.628 0.2577 29.23)", black).map(|c| c.to_rgba8().to_u8_array()),
            Some([255, 0, 0, 255])
        );
        assert_eq!(
            color("oklch(100% 0 0)", black).map(|c| c.to_rgba8().to_u8_array()),
            Some([255, 255, 255, 255])
        );
        let half = color("color-mix(in oklab, #000 50%, transparent)", black).unwrap();
        assert_eq!(half.to_rgba8().to_u8_array(), [0, 0, 0, 128]);
        assert_eq!(
            color("rebeccapurple", black),
            Some(Color::from_rgb8(0x66, 0x33, 0x99))
        );
        assert_eq!(
            px("clamp(10px, 50vw, 300px)", 16.0, (1000.0, 0.0)),
            Some(300.0)
        );
        assert_eq!(px("min(2rem, 40px)", 16.0, (0.0, 0.0)), Some(32.0));
        assert_eq!(px("calc((100px - 20px) / 2)", 16.0, (0.0, 0.0)), Some(40.0));
    }

    #[test]
    fn keywords_inheritance_and_order_of_em() {
        let parent = Inherited {
            font_size: 20.0,
            line_height: LineHeight::Factor(1.5),
            ..Inherited::default()
        };
        // `padding: 1em` before `font-size` in the same rule is of the new size.
        let c = compute(
            "button",
            &["padding: 1em; font: inherit; font-size: 10px; color: inherit"],
            &parent,
            (0.0, 0.0),
        );
        assert_eq!(c.layout.padding.left, length(10.0));
        assert_eq!(c.text.line_px(), 15.0);
        assert_eq!(c.text.font_weight, parent.font_weight);
        let h = compute(
            "h1",
            &[
                "border-radius: 0 0 8px 8px; transform: translateY(-1px) scale(1.1); box-shadow: 0 1px 2px #000, inset 0 0 0 1px red",
            ],
            &parent,
            (0.0, 0.0),
        );
        assert_eq!(h.radii, [0.0, 0.0, 8.0, 8.0]);
        assert_eq!(h.transform.len(), 2);
        assert_eq!(h.shadows.len(), 2);
        assert!(h.shadows[1].inset);
        let child = compute("div", &["pointer-events: none"], &parent, (0.0, 0.0));
        assert!(
            compute("span", &[], &child.text, (0.0, 0.0))
                .text
                .no_pointer
        );
    }

    #[test]
    fn grid_tracks_repeat_and_lengths_calc() {
        assert_eq!(tracks("repeat(7, 1fr) 20px", 16.0, (0.0, 0.0)).len(), 8);
        assert_eq!(px("calc(100px - 2rem)", 16.0, (0.0, 0.0)), Some(68.0));
        let g = gradient(
            "linear-gradient(to right, #000, rgba(255,255,255,0.5) 80%)",
            Color::BLACK,
        )
        .unwrap();
        assert_eq!((g.angle, g.stops.len(), g.stops[1].0), (90.0, 2, 0.8));
    }

    /// The build names what this engine does not draw from the list in
    /// `rustx-compiler/src/css.rs`: every property there is one `compute` reads.
    #[test]
    fn every_property_the_build_accepts_is_read_here() {
        let list = include_str!("../../rustx-compiler/src/css.rs");
        let list = &list[list.find("pub const PROPERTIES").unwrap()..];
        let list = &list[..list.find("];").unwrap()];
        let here = include_str!("style.rs");
        let names: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
        assert!(names.len() > 100);
        for name in names {
            assert!(
                here.contains(&format!("\"{name}\"")),
                "`{name}` is accepted by the build but not read by style.rs"
            );
        }
    }
}

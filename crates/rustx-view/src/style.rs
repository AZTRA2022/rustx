//! Declarations (`display:flex;gap:8px`) read into what layout and paint
//! need, without a CSS engine: the properties a `.rsx` page writes inline.
//!
//! shortcut: inline declarations and a few element defaults only, no
//! selectors or style sheets; phase 3 task 3 compiles sheets at build time.

use peniko::Color;
use taffy::prelude::*;
use taffy::{Overflow, Point};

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
        }
    }
}

/// One element's resolved style.
#[derive(Clone, Debug)]
pub struct Computed {
    pub layout: Style,
    pub hidden: bool,
    pub inline: bool,
    pub text: Inherited,
    pub background: Option<Color>,
    pub border_color: Color,
    pub radius: f64,
    pub opacity: f32,
    pub z_index: i32,
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub stroke_width: f64,
}

/// The theme's variables (`base.rs` of rustx-webview, light).
pub fn variable(name: &str) -> Option<&'static str> {
    Some(match name {
        "--rx-bg" => "#fff",
        "--rx-fg" => "#000",
        "--rx-muted" => "#666",
        "--rx-border" => "#eaeaea",
        "--rx-accent" => "#0070f3",
        "--rx-danger" => "#c62a2f",
        _ => return None,
    })
}

/// `var(--x)` replaced by its value, recursively, with a fallback.
fn substitute(value: &str) -> String {
    let mut out = value.to_string();
    for _ in 0..8 {
        let Some(at) = out.find("var(") else { break };
        let Some(end) = out[at..].find(')').map(|e| at + e) else { break };
        let inner = &out[at + 4..end];
        let (name, fallback) = inner.split_once(',').unwrap_or((inner, ""));
        let got = variable(name.trim()).map_or_else(|| fallback.trim().to_string(), str::to_string);
        out.replace_range(at..=end, &got);
    }
    out
}

pub fn color(value: &str, current: Color) -> Option<Color> {
    let v = value.trim().to_ascii_lowercase();
    if v == "currentcolor" {
        return Some(current);
    }
    if v == "transparent" {
        return Some(Color::TRANSPARENT);
    }
    if let Some(hex) = v.strip_prefix('#') {
        let digit = |i: usize, n: usize| u8::from_str_radix(&hex[i..i + n], 16).ok();
        let (r, g, b, a) = match hex.len() {
            3 | 4 => {
                let one = |i| digit(i, 1).map(|d| d * 17);
                (one(0)?, one(1)?, one(2)?, if hex.len() == 4 { one(3)? } else { 255 })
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
    if let Some(args) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")) {
        let parts: Vec<f32> = args
            .trim_end_matches(')')
            .split([',', ' ', '/'])
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.trim().trim_end_matches('%').parse().ok())
            .collect();
        let a = parts.get(3).copied().unwrap_or(1.0);
        return Some(Color::from_rgba8(
            *parts.first()? as u8,
            *parts.get(1)? as u8,
            *parts.get(2)? as u8,
            (a.clamp(0.0, 1.0) * 255.0) as u8,
        ));
    }
    Some(match v.as_str() {
        "black" => Color::BLACK,
        "white" => Color::WHITE,
        "red" => Color::from_rgb8(255, 0, 0),
        "green" => Color::from_rgb8(0, 128, 0),
        "blue" => Color::from_rgb8(0, 0, 255),
        "gray" | "grey" => Color::from_rgb8(128, 128, 128),
        _ => return None,
    })
}

/// A length in px: `12px`, `1.5rem`, `2em`, `50vh`.
pub fn px(value: &str, font_size: f32, viewport: (f32, f32)) -> Option<f32> {
    let v = value.trim();
    let num = |s: &str| s.trim().parse::<f32>().ok();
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
    num(v)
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
    if v == "auto" {
        return Some(Dimension::auto());
    }
    if let Some(p) = v.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|p| Dimension::percent(p / 100.0));
    }
    px(v, fs, vp).map(Dimension::length)
}

/// `a b c d` as CSS's top, right, bottom, left.
fn sides<T: Copy>(value: &str, one: impl Fn(&str) -> Option<T>) -> Option<Rect<T>> {
    let v: Vec<T> = value.split_whitespace().map(&one).collect::<Option<_>>()?;
    let (t, r, b, l) = match v.as_slice() {
        [a] => (*a, *a, *a, *a),
        [a, b] => (*a, *b, *a, *b),
        [a, b, c] => (*a, *b, *c, *b),
        [a, b, c, d] => (*a, *b, *c, *d),
        _ => return None,
    };
    Some(Rect { left: l, right: r, top: t, bottom: b })
}

fn align(value: &str) -> Option<AlignItems> {
    Some(match value.trim() {
        "center" => AlignItems::CENTER,
        "flex-start" | "start" => AlignItems::FLEX_START,
        "flex-end" | "end" => AlignItems::FLEX_END,
        "stretch" => AlignItems::STRETCH,
        "baseline" => AlignItems::BASELINE,
        _ => return None,
    })
}

fn justify(value: &str) -> Option<JustifyContent> {
    Some(match value.trim() {
        "center" => JustifyContent::CENTER,
        "flex-start" | "start" => JustifyContent::FLEX_START,
        "flex-end" | "end" => JustifyContent::FLEX_END,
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
        return n.parse::<f32>().ok().map(fr);
    }
    if v == "auto" {
        return Some(auto());
    }
    if let Some(p) = v.strip_suffix('%') {
        return p.parse::<f32>().ok().map(|p| percent(p / 100.0));
    }
    px(v, fs, vp).map(length)
}

/// The elements whose content flows as text, and their defaults.
pub const INLINE: &[&str] = &["span", "a", "code", "b", "strong", "em", "i", "small", "label", "kbd", "abbr", "u", "s", "sub", "sup", "mark"];

/// An element's style: its tag's defaults, then its declarations.
pub fn compute(tag: &str, declarations: &str, parent: &Inherited, viewport: (f32, f32)) -> Computed {
    let mut text = parent.clone();
    let mut c = Computed {
        layout: Style { display: Display::Block, ..Default::default() },
        hidden: matches!(tag, "head" | "script" | "style" | "title" | "meta" | "link" | "template"),
        inline: INLINE.contains(&tag),
        text: parent.clone(),
        background: None,
        border_color: parent.color,
        radius: 0.0,
        opacity: 1.0,
        z_index: 0,
        fill: None,
        stroke: None,
        stroke_width: 1.0,
    };
    // Element defaults (an abridged user-agent sheet).
    match tag {
        "h1" => {
            text.font_size = parent.font_size * 2.0;
            text.font_weight = 700.0;
        }
        "h2" => {
            text.font_size = parent.font_size * 1.5;
            text.font_weight = 700.0;
        }
        "h3" => {
            text.font_size = parent.font_size * 1.17;
            text.font_weight = 700.0;
        }
        "b" | "strong" | "th" => text.font_weight = 700.0,
        "code" | "pre" | "kbd" => text.monospace = true,
        "button" => {
            c.layout.padding = Rect { left: length(6.0), right: length(6.0), top: length(1.0), bottom: length(1.0) };
            c.layout.border = Rect { left: length(2.0), right: length(2.0), top: length(2.0), bottom: length(2.0) };
            c.background = Some(Color::from_rgb8(0xef, 0xef, 0xef));
            c.border_color = Color::from_rgb8(0x76, 0x76, 0x76);
            text.font_size = 13.3333;
            c.inline = false;
            c.layout.display = Display::Flex;
            c.layout.justify_content = JustifyContent::CENTER;
            c.layout.align_items = AlignItems::CENTER;
        }
        "ol" | "ul" => {
            c.layout.padding.left = length(40.0);
        }
        _ => {}
    }
    let fs = |t: &Inherited| t.font_size;
    let mut border_width: Option<f32> = None;
    for decl in declarations.split(';') {
        let Some((name, value)) = decl.split_once(':') else { continue };
        let name = name.trim().to_ascii_lowercase();
        let value = substitute(value.trim());
        let value = value.trim_end_matches("!important").trim();
        let l = &mut c.layout;
        match name.as_str() {
            "display" => match value {
                "none" => c.hidden = true,
                "flex" | "inline-flex" => {
                    l.display = Display::Flex;
                    c.inline = false;
                }
                "grid" | "inline-grid" => {
                    l.display = Display::Grid;
                    c.inline = false;
                }
                "block" | "inline-block" | "list-item" => {
                    l.display = Display::Block;
                    c.inline = false;
                }
                "inline" => c.inline = true,
                _ => {}
            },
            "flex-direction" => {
                l.flex_direction = match value {
                    "column" => FlexDirection::Column,
                    "row-reverse" => FlexDirection::RowReverse,
                    "column-reverse" => FlexDirection::ColumnReverse,
                    _ => FlexDirection::Row,
                }
            }
            "flex-wrap" => l.flex_wrap = if value == "wrap" { FlexWrap::Wrap } else { FlexWrap::NoWrap },
            "flex" => {
                let parts: Vec<&str> = value.split_whitespace().collect();
                if let Some(g) = parts.first().and_then(|g| g.parse().ok()) {
                    l.flex_grow = g;
                    l.flex_shrink = 1.0;
                    l.flex_basis = Dimension::percent(0.0);
                }
            }
            "flex-grow" => l.flex_grow = value.parse().unwrap_or(0.0),
            "flex-shrink" => l.flex_shrink = value.parse().unwrap_or(1.0),
            "align-items" => l.align_items = align(value).unwrap_or(l.align_items),
            "align-self" => l.align_self = align(value),
            "justify-items" => l.justify_items = align(value).unwrap_or(l.justify_items),
            "justify-self" => l.justify_self = align(value),
            "justify-content" => l.justify_content = justify(value).unwrap_or(l.justify_content),
            "align-content" => l.align_content = justify(value).unwrap_or(l.align_content),
            "gap" => {
                let parts: Vec<&str> = value.split_whitespace().collect();
                if let (Some(r), Some(cg)) = (lp(parts[0], fs(&text), viewport), lp(parts.last().unwrap_or(&"0"), fs(&text), viewport)) {
                    l.gap = Size { width: cg, height: r };
                }
            }
            "row-gap" => l.gap.height = lp(value, fs(&text), viewport).unwrap_or(l.gap.height),
            "column-gap" => l.gap.width = lp(value, fs(&text), viewport).unwrap_or(l.gap.width),
            "width" => l.size.width = dim(value, fs(&text), viewport).unwrap_or(l.size.width),
            "height" => l.size.height = dim(value, fs(&text), viewport).unwrap_or(l.size.height),
            "min-width" => l.min_size.width = lpa(value, fs(&text), viewport).unwrap_or(l.min_size.width),
            "min-height" => l.min_size.height = lpa(value, fs(&text), viewport).unwrap_or(l.min_size.height),
            "max-width" => l.max_size.width = lpa(value, fs(&text), viewport).unwrap_or(l.max_size.width),
            "max-height" => l.max_size.height = lpa(value, fs(&text), viewport).unwrap_or(l.max_size.height),
            "padding" => {
                if let Some(r) = sides(value, |v| lp(v, fs(&text), viewport)) {
                    l.padding = r;
                }
            }
            "padding-left" => l.padding.left = lp(value, fs(&text), viewport).unwrap_or(l.padding.left),
            "padding-right" => l.padding.right = lp(value, fs(&text), viewport).unwrap_or(l.padding.right),
            "padding-top" => l.padding.top = lp(value, fs(&text), viewport).unwrap_or(l.padding.top),
            "padding-bottom" => l.padding.bottom = lp(value, fs(&text), viewport).unwrap_or(l.padding.bottom),
            "margin" => {
                if let Some(r) = sides(value, |v| lpa(v, fs(&text), viewport)) {
                    l.margin = r;
                }
            }
            "margin-left" => l.margin.left = lpa(value, fs(&text), viewport).unwrap_or(l.margin.left),
            "margin-right" => l.margin.right = lpa(value, fs(&text), viewport).unwrap_or(l.margin.right),
            "margin-top" => l.margin.top = lpa(value, fs(&text), viewport).unwrap_or(l.margin.top),
            "margin-bottom" => l.margin.bottom = lpa(value, fs(&text), viewport).unwrap_or(l.margin.bottom),
            "box-sizing" => {
                l.box_sizing = if value == "content-box" { BoxSizing::ContentBox } else { BoxSizing::BorderBox }
            }
            "position" => {
                l.position = if matches!(value, "absolute" | "fixed") { Position::Absolute } else { Position::Relative }
            }
            "top" => l.inset.top = lpa(value, fs(&text), viewport).unwrap_or(l.inset.top),
            "left" => l.inset.left = lpa(value, fs(&text), viewport).unwrap_or(l.inset.left),
            "right" => l.inset.right = lpa(value, fs(&text), viewport).unwrap_or(l.inset.right),
            "bottom" => l.inset.bottom = lpa(value, fs(&text), viewport).unwrap_or(l.inset.bottom),
            "z-index" => c.z_index = value.parse().unwrap_or(0),
            "overflow" => {
                let o = if matches!(value, "hidden" | "clip") { Overflow::Hidden } else { Overflow::Visible };
                l.overflow = Point { x: o, y: o };
            }
            "grid-template-rows" => {
                l.grid_template_rows = value.split_whitespace().filter_map(|t| track(t, fs(&text), viewport)).collect();
            }
            "grid-template-columns" => {
                l.grid_template_columns = value.split_whitespace().filter_map(|t| track(t, fs(&text), viewport)).collect();
            }
            "grid-row-start" => {
                if let Ok(n) = value.parse::<i16>() {
                    l.grid_row.start = line(n);
                }
            }
            "grid-column-start" => {
                if let Ok(n) = value.parse::<i16>() {
                    l.grid_column.start = line(n);
                }
            }
            "border" => {
                for part in value.split_whitespace() {
                    if let Some(w) = px(part, fs(&text), viewport) {
                        border_width = Some(w);
                    } else if let Some(col) = color(part, text.color) {
                        c.border_color = col;
                    } else if part == "none" || part == "0" {
                        border_width = Some(0.0);
                    }
                }
                if value == "0" || value == "none" {
                    border_width = Some(0.0);
                }
            }
            "border-width" => border_width = px(value, fs(&text), viewport),
            "border-color" => c.border_color = color(value, text.color).unwrap_or(c.border_color),
            "border-radius" => c.radius = px(value, fs(&text), viewport).unwrap_or(0.0) as f64,
            "background" | "background-color" => c.background = color(value, text.color),
            "color" => {
                if let Some(col) = color(value, parent.color) {
                    text.color = col;
                }
            }
            "opacity" => c.opacity = value.parse().unwrap_or(1.0),
            "font-size" => text.font_size = px(value, parent.font_size, viewport).unwrap_or(text.font_size),
            "font-weight" => {
                text.font_weight = match value {
                    "bold" => 700.0,
                    "normal" => 400.0,
                    v => v.parse().unwrap_or(text.font_weight),
                }
            }
            "font-family" => {
                if value != "inherit" {
                    text.monospace = value.contains("mono");
                    text.font_family = value.to_string();
                }
            }
            "font" if value == "inherit" => {}
            "line-height" => {
                text.line_height = match value.parse::<f32>() {
                    Ok(n) => Some(n * text.font_size),
                    Err(_) => px(value, text.font_size, viewport),
                }
            }
            "letter-spacing" => {
                text.letter_spacing = match value.strip_suffix("em") {
                    Some(n) => n.parse::<f32>().unwrap_or(0.0) * text.font_size,
                    None => px(value, text.font_size, viewport).unwrap_or(0.0),
                }
            }
            "fill" => c.fill = Some(value.to_string()),
            "stroke" => c.stroke = Some(value.to_string()),
            "stroke-width" => c.stroke_width = value.parse().unwrap_or(1.0),
            _ => {}
        }
    }
    if let Some(w) = border_width {
        c.layout.border = Rect { left: length(w), right: length(w), top: length(w), bottom: length(w) };
    }
    // Text inherited before the element's own color was known.
    if c.border_color == parent.color {
        c.border_color = text.color;
    }
    c.text = text;
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_become_layout_and_paint() {
        let c = compute(
            "div",
            "display:flex;gap:8px 4px;padding:2px 4px;background:var(--rx-fg);color:var(--rx-bg);border:1px solid var(--rx-border);border-radius:999px;font-size:1.5rem",
            &Inherited::default(),
            (800.0, 600.0),
        );
        assert_eq!(c.layout.display, Display::Flex);
        assert_eq!(c.layout.gap, Size { width: length(4.0), height: length(8.0) });
        assert_eq!(c.layout.padding.left, length(4.0));
        assert_eq!(c.background, Some(Color::BLACK));
        assert_eq!(c.text.color, Color::WHITE);
        assert_eq!(c.border_color, Color::from_rgb8(0xea, 0xea, 0xea));
        assert_eq!(c.layout.border.top, length(1.0));
        assert_eq!(c.text.font_size, 24.0);
    }

    #[test]
    fn colors_read_as_css_writes_them() {
        assert_eq!(color("#f00", Color::BLACK), Some(Color::from_rgb8(255, 0, 0)));
        assert_eq!(color("rgba(127,127,127,0.5)", Color::BLACK), Some(Color::from_rgba8(127, 127, 127, 127)));
        assert_eq!(color("currentColor", Color::WHITE), Some(Color::WHITE));
    }
}

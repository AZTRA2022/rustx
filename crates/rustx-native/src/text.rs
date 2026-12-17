//! Text the native engine draws itself, outside Blitz's own layout: field
//! placeholders (src/placeholder.rs) and canvas `fillText` (src/canvas.rs).
//!
//! One font context for the thread (the system's fonts, or `RUSTX_FONTS`):
//! the document's is private to Blitz, so a web font the page loaded falls
//! back to the system's family of the same kind here.

use std::cell::RefCell;

use anyrender::{Glyph, PaintScene};
use kurbo::Affine;
use parley::{
    FontContext, FontFamily, FontStyle, FontWeight, Layout, LayoutContext, StyleProperty,
};
use peniko::Fill;

thread_local! {
    static CONTEXTS: RefCell<Option<(FontContext, LayoutContext<()>)>> = const { RefCell::new(None) };
}

/// A font as CSS gives it: family list, size in pixels, weight, italic.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Font {
    pub family: String,
    pub size: f32,
    pub weight: f32,
    pub italic: bool,
}

impl Font {
    /// The canvas `font` shorthand: `[style] [variant] [weight] size[/line-height] family`.
    pub(crate) fn parse(css: &str) -> Font {
        let mut font = Font {
            family: "sans-serif".into(),
            size: 10.0,
            weight: 400.0,
            italic: false,
        };
        let mut rest = css.trim();
        loop {
            let (word, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let lower = word.to_ascii_lowercase();
            match lower.as_str() {
                "italic" | "oblique" => font.italic = true,
                "normal" | "small-caps" => {}
                "bold" | "bolder" => font.weight = 700.0,
                "lighter" => font.weight = 300.0,
                w if w.parse::<f32>().is_ok() && !w.ends_with("px") => {
                    font.weight = w.parse().unwrap_or(400.0)
                }
                _ => break,
            }
            rest = after.trim_start();
            if rest.is_empty() {
                return font;
            }
        }
        let (size, family) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let size = size.split('/').next().unwrap_or(size);
        let number = |s: &str, unit: &str| s.strip_suffix(unit).and_then(|n| n.parse::<f32>().ok());
        font.size = number(size, "px")
            .or_else(|| number(size, "pt").map(|n| n * 4.0 / 3.0))
            .or_else(|| number(size, "rem").map(|n| n * 16.0))
            .or_else(|| number(size, "em").map(|n| n * 16.0))
            .unwrap_or(10.0);
        if !family.trim().is_empty() {
            font.family = family.trim().to_string();
        }
        font
    }
}

/// `text` laid out on one line (or wrapped at `width`) in `font`, at
/// `scale` device pixels per CSS pixel.
pub(crate) fn layout(text: &str, font: &Font, scale: f32, width: Option<f32>) -> Layout<()> {
    CONTEXTS.with(|cell| {
        let mut cell = cell.borrow_mut();
        let (fonts, layouts) = cell.get_or_insert_with(|| {
            let fonts = crate::fonts::context().unwrap_or_else(|| FontContext {
                collection: parley::fontique::Collection::new(
                    parley::fontique::CollectionOptions {
                        shared: true,
                        system_fonts: true,
                    },
                ),
                source_cache: Default::default(),
            });
            (fonts, LayoutContext::new())
        });
        let mut builder = layouts.ranged_builder(fonts, text, scale, true);
        builder.push_default(StyleProperty::FontFamily(FontFamily::Source(
            font.family.as_str().into(),
        )));
        builder.push_default(StyleProperty::FontSize(font.size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(font.weight)));
        if font.italic {
            builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(width);
        layout
    })
}

/// The first line's ascent and descent, and the baseline's distance from
/// the layout's top, in the layout's pixels.
pub(crate) fn metrics(layout: &Layout<()>) -> (f32, f32, f32) {
    layout
        .lines()
        .next()
        .map(|l| {
            let m = l.metrics();
            (
                m.baseline - m.content_block_min_coord,
                m.content_block_max_coord - m.baseline,
                m.baseline,
            )
        })
        .unwrap_or((0.0, 0.0, 0.0))
}

/// Paints `layout`'s glyphs with `paint`, the layout's top-left at `at`.
pub(crate) fn draw(
    scene: &mut impl PaintScene,
    layout: &Layout<()>,
    at: Affine,
    paint: &anyrender::Paint,
    style: Option<&kurbo::Stroke>,
) {
    for line in layout.lines() {
        for item in line.items() {
            let parley::PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            let font_run = run.run();
            let coords: &[anyrender::NormalizedCoord] =
                bytemuck::cast_slice(font_run.normalized_coords());
            let glyphs = run.positioned_glyphs().map(|g| Glyph {
                id: g.id as _,
                x: g.x,
                y: g.y,
            });
            match style {
                Some(stroke) => scene.draw_glyphs(
                    font_run.font(),
                    font_run.font_size(),
                    anyrender::GlyphPixelSnap::Hinted,
                    coords,
                    kurbo::Vec2::ZERO,
                    stroke,
                    paint,
                    1.0,
                    at,
                    None,
                    glyphs,
                    anyrender::AntiAliasing::Enabled,
                ),
                None => scene.draw_glyphs(
                    font_run.font(),
                    font_run.font_size(),
                    anyrender::GlyphPixelSnap::Hinted,
                    coords,
                    kurbo::Vec2::ZERO,
                    Fill::NonZero,
                    paint,
                    1.0,
                    at,
                    None,
                    glyphs,
                    anyrender::AntiAliasing::Enabled,
                ),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Font;

    #[test]
    fn the_canvas_font_shorthand() {
        assert_eq!(
            Font::parse("10px sans-serif"),
            Font {
                family: "sans-serif".into(),
                size: 10.0,
                weight: 400.0,
                italic: false
            }
        );
        assert_eq!(
            Font::parse("italic bold 12px/1.5 Inter, \"Open Sans\", sans-serif"),
            Font {
                family: "Inter, \"Open Sans\", sans-serif".into(),
                size: 12.0,
                weight: 700.0,
                italic: true
            }
        );
        assert_eq!(Font::parse("600 1.5rem monospace").size, 24.0);
        assert_eq!(Font::parse("600 1.5rem monospace").weight, 600.0);
    }
}

//! `placeholder` text in empty fields, which Blitz does not draw.
//!
//! After Blitz paints a frame, each empty `<input>` or `<textarea>` with a
//! `placeholder` gets the text in the field's own font and colour at half
//! opacity (the browsers' default `::placeholder` look), at the start of its
//! content box, vertically centred as Blitz centres a single-line field's
//! text. A field another box covers (a dialog, a menu) is left alone: the
//! middle of the field must hit the field.
//!
//! Laid out with a font context of its own (the system's fonts, or
//! `RUSTX_FONTS`): the document's is private to Blitz, so a web font the
//! page loaded falls back to the system's sans-serif here.

use std::cell::RefCell;

use anyrender::{Glyph, PaintScene};
use blitz_dom::{BaseDocument, local_name};
use kurbo::Affine;
use parley::{FontContext, FontFamily, LayoutContext, StyleProperty};
use peniko::{Color, Fill};
use style_traits::ToCss;

thread_local! {
    /// The fields found by the last `collect`, painted by `paint`.
    static PENDING: RefCell<(Vec<Field>, f64)> = const { RefCell::new((Vec::new(), 1.0)) };
    static CONTEXTS: RefCell<Option<(FontContext, LayoutContext<()>)>> = const { RefCell::new(None) };
}

struct Field {
    text: String,
    family: String,
    size: f32,
    color: Color,
    x: f64,
    y: f64,
    width: f32,
    height: f32,
    multiline: bool,
}

/// Notes the placeholders to paint, once the document is laid out (the
/// window's renderer paints without the document at hand).
pub(crate) fn collect(doc: &BaseDocument) {
    let found = fields(doc);
    PENDING.with(|p| *p.borrow_mut() = (found, doc.viewport().scale_f64()));
}

/// The empty fields with a placeholder that show on screen.
fn fields(doc: &BaseDocument) -> Vec<Field> {
    let mut out = Vec::new();
    for (id, node) in doc.tree().iter() {
        let Some(el) = node.element_data() else { continue };
        let Some(text) = el.attr(local_name!("placeholder")) else { continue };
        let Some(input) = el.text_input_data() else {
            if crate::render::frame_log() {
                eprintln!("rustx-native placeholder: `{text}` not drawn, <{}> has no text field", el.name.local);
            }
            continue;
        };
        if text.is_empty() || !input.editor.raw_text().is_empty() {
            continue;
        }
        let Some(style) = node.primary_styles() else { continue };
        let Some(rect) = doc.get_client_bounding_rect(id) else { continue };
        let layout = node.final_layout();
        let (left, top) = (layout.border.left + layout.padding.left, layout.border.top + layout.padding.top);
        let width = layout.content_box_width();
        let height = layout.content_box_height();
        if width <= 0.0 || height <= 0.0 {
            continue;
        }
        let x = rect.x + left as f64;
        let y = rect.y + top as f64;
        // Covered by something else: the middle of the field hits another
        // element. (Not where the text starts: a search field's icon sits
        // there, over the field's padding.)
        let hit = doc.hit((x + width as f64 / 2.0) as f32, (y + height as f64 / 2.0) as f32);
        if hit.is_none_or(|h| h.node_id != id && !doc.get_node(h.node_id).is_some_and(|n| n.parent == Some(id))) {
            if crate::render::frame_log() {
                let by = hit.and_then(|h| doc.get_node(h.node_id)).and_then(|n| n.element_data().map(|e| format!("<{} class=\"{:.80}\">", e.name.local, e.attr(local_name!("class")).unwrap_or(""))));
                eprintln!("rustx-native placeholder: `{text}` not drawn, its field is covered by {}", by.unwrap_or_else(|| "nothing (outside the window)".into()));
            }
            continue;
        }
        let font = style.get_font();
        let color = style.get_inherited_text().color.to_color_space(style::color::ColorSpace::Srgb);
        let [r, g, b, a] = *color.raw_components();
        out.push(Field {
            text: text.to_string(),
            family: font.font_family.to_css_string(),
            size: font.font_size.computed_size().px(),
            color: Color::new([r, g, b, a * 0.5]),
            x,
            y: y + node.text_input_v_centering_offset(),
            width,
            height,
            multiline: input.is_multiline,
        });
    }
    out
}

/// Paints the placeholders `collect` found over the frame.
pub(crate) fn paint(scene: &mut impl PaintScene) {
    let (fields, scale) = PENDING.with(|p| {
        let mut p = p.borrow_mut();
        (std::mem::take(&mut p.0), p.1)
    });
    if fields.is_empty() {
        return;
    }
    CONTEXTS.with(|cell| {
        let mut cell = cell.borrow_mut();
        let (fonts, layouts) = cell.get_or_insert_with(|| {
            let fonts = crate::fonts::context().unwrap_or_else(|| FontContext {
                collection: parley::fontique::Collection::new(parley::fontique::CollectionOptions {
                    shared: true,
                    system_fonts: true,
                }),
                source_cache: Default::default(),
            });
            (fonts, LayoutContext::new())
        });
        for field in &fields {
            let mut builder = layouts.ranged_builder(fonts, &field.text, scale as f32, true);
            builder.push_default(StyleProperty::FontFamily(FontFamily::Source(field.family.as_str().into())));
            builder.push_default(StyleProperty::FontSize(field.size));
            let mut layout = builder.build(&field.text);
            layout.break_all_lines(field.multiline.then_some(field.width * scale as f32));
            let clip = kurbo::Rect::new(
                field.x * scale,
                field.y * scale - 2.0,
                (field.x + field.width as f64) * scale,
                (field.y + field.height as f64) * scale + 2.0,
            );
            scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &clip);
            let at = Affine::translate((field.x * scale, field.y * scale));
            for line in layout.lines() {
                for item in line.items() {
                    let parley::PositionedLayoutItem::GlyphRun(run) = item else { continue };
                    let font_run = run.run();
                    let coords: &[anyrender::NormalizedCoord] = bytemuck::cast_slice(font_run.normalized_coords());
                    scene.draw_glyphs(
                        font_run.font(),
                        font_run.font_size(),
                        anyrender::GlyphPixelSnap::Hinted,
                        coords,
                        kurbo::Vec2::ZERO,
                        Fill::NonZero,
                        &anyrender::Paint::from(field.color),
                        1.0,
                        at,
                        None,
                        run.positioned_glyphs().map(|g| Glyph { id: g.id as _, x: g.x, y: g.y }),
                        anyrender::AntiAliasing::Enabled,
                    );
                }
            }
            scene.pop_layer();
        }
        PENDING.with(|p| p.borrow_mut().0 = fields);
    });
}

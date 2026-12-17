//! `placeholder` text in empty fields, which Blitz does not draw.
//!
//! After Blitz paints a frame, each empty `<input>` or `<textarea>` with a
//! `placeholder` gets the text in the field's own font and colour at half
//! opacity (the browsers' default `::placeholder` look), at the start of its
//! content box, vertically centred as Blitz centres a single-line field's
//! text. A field another box covers (a dialog, a menu) is left alone: the
//! middle of the field must hit the field.
//!
//! Laid out by src/text.rs (its own font context: a web font the page
//! loaded falls back to the system's family here).

use std::cell::RefCell;

use anyrender::PaintScene;
use blitz_dom::{BaseDocument, local_name};
use kurbo::Affine;
use peniko::{Color, Fill};
use style_traits::ToCss;

thread_local! {
    /// The fields found by the last `collect`, painted by `paint`.
    static PENDING: RefCell<(Vec<Field>, f64)> = const { RefCell::new((Vec::new(), 1.0)) };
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
        let Some(el) = node.element_data() else {
            continue;
        };
        let Some(text) = el.attr(local_name!("placeholder")) else {
            continue;
        };
        let Some(input) = el.text_input_data() else {
            if crate::render::frame_log() {
                eprintln!(
                    "rustx-native placeholder: `{text}` not drawn, <{}> has no text field",
                    el.name.local
                );
            }
            continue;
        };
        if text.is_empty() || !input.editor.raw_text().is_empty() {
            continue;
        }
        let Some(style) = node.primary_styles() else {
            continue;
        };
        let Some(rect) = doc.get_client_bounding_rect(id) else {
            continue;
        };
        let layout = node.final_layout();
        let (left, top) = (
            layout.border.left + layout.padding.left,
            layout.border.top + layout.padding.top,
        );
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
        let hit = doc.hit(
            (x + width as f64 / 2.0) as f32,
            (y + height as f64 / 2.0) as f32,
        );
        if hit.is_none_or(|h| {
            h.node_id != id
                && !doc
                    .get_node(h.node_id)
                    .is_some_and(|n| n.parent == Some(id))
        }) {
            if crate::render::frame_log() {
                let by = hit.and_then(|h| doc.get_node(h.node_id)).and_then(|n| {
                    n.element_data().map(|e| {
                        format!(
                            "<{} class=\"{:.80}\">",
                            e.name.local,
                            e.attr(local_name!("class")).unwrap_or("")
                        )
                    })
                });
                eprintln!(
                    "rustx-native placeholder: `{text}` not drawn, its field is covered by {}",
                    by.unwrap_or_else(|| "nothing (outside the window)".into())
                );
            }
            continue;
        }
        let font = style.get_font();
        let color = style
            .get_inherited_text()
            .color
            .to_color_space(style::color::ColorSpace::Srgb);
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
    for field in &fields {
        let font = crate::text::Font {
            family: field.family.clone(),
            size: field.size,
            weight: 400.0,
            italic: false,
        };
        let layout = crate::text::layout(
            &field.text,
            &font,
            scale as f32,
            field.multiline.then_some(field.width * scale as f32),
        );
        let clip = kurbo::Rect::new(
            field.x * scale,
            field.y * scale - 2.0,
            (field.x + field.width as f64) * scale,
            (field.y + field.height as f64) * scale + 2.0,
        );
        scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &clip);
        crate::text::draw(
            scene,
            &layout,
            Affine::translate((field.x * scale, field.y * scale)),
            &anyrender::Paint::from(field.color),
            None,
        );
        scene.pop_layer();
    }
    PENDING.with(|p| p.borrow_mut().0 = fields);
}

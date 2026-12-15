//! `<canvas>` 2D, drawn by the same Vello CPU renderer as the window.
//!
//! `js/dom.js` keeps the context's state (transform, styles, path) and sends
//! each drawing as a command in canvas pixels: paths are already transformed
//! and arcs already curves, so this side only fills, strokes and clips. The
//! commands since the canvas was last cleared whole are painted into an RGBA
//! buffer that becomes the element's image, which Blitz lays out and paints
//! as it does an `<img>`.

use std::sync::Arc;

use anyrender::{AntiAliasing, ImageRenderer, PaintScene};
use blitz_dom::node::{ImageData, RasterImageData, SpecialElementData};
use kurbo::{Affine, BezPath, Cap, Join, Point, Stroke};
use peniko::{BlendMode, Brush, Color, ColorStop, Compose, Fill, Gradient, Mix};
use serde_json::Value as Json;

/// The largest canvas painted, per side: a bigger one is a mistake, not a
/// picture, and its buffer would be most of the budget.
const MAX_SIDE: u32 = 4096;

fn num(v: &Json) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn color(v: &Json, alpha: f32) -> Color {
    let parsed = v.as_str().and_then(|s| peniko::color::parse_color(s).ok()).map(|c| c.to_alpha_color()).unwrap_or(Color::BLACK);
    parsed.multiply_alpha(alpha)
}

/// A paint: a CSS color, or `["lin", x0, y0, x1, y1, [[offset, color], …]]`
/// / `["rad", x0, y0, r0, x1, y1, r1, stops]`.
fn brush(v: &Json, alpha: f32) -> Brush {
    let Some(parts) = v.as_array() else { return Brush::Solid(color(v, alpha)) };
    let stops = |at: usize| -> Vec<ColorStop> {
        parts
            .get(at)
            .and_then(Json::as_array)
            .map(|s| {
                s.iter()
                    .filter_map(|stop| {
                        let stop = stop.as_array()?;
                        Some(ColorStop::from((num(stop.first()?) as f32, color(stop.get(1)?, alpha))))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    match parts.first().and_then(Json::as_str) {
        Some("lin") => Brush::Gradient(
            Gradient::new_linear(Point::new(num(&parts[1]), num(&parts[2])), Point::new(num(&parts[3]), num(&parts[4])))
                .with_stops(stops(5).as_slice()),
        ),
        Some("rad") => Brush::Gradient(
            Gradient::new_two_point_radial(
                Point::new(num(&parts[1]), num(&parts[2])),
                num(&parts[3]) as f32,
                Point::new(num(&parts[4]), num(&parts[5])),
                num(&parts[6]) as f32,
            )
            .with_stops(stops(7).as_slice()),
        ),
        _ => Brush::Solid(Color::BLACK),
    }
}

/// `["M", x, y, "L", x, y, "C", x1, y1, x2, y2, x, y, "Q", …, "Z"]`.
fn path(v: &Json) -> BezPath {
    let mut out = BezPath::new();
    let Some(items) = v.as_array() else { return out };
    let mut i = 0;
    let p = |at: usize| Point::new(items.get(at).map(num).unwrap_or(0.0), items.get(at + 1).map(num).unwrap_or(0.0));
    while i < items.len() {
        match items[i].as_str() {
            Some("M") => {
                out.move_to(p(i + 1));
                i += 3;
            }
            Some("L") => {
                out.line_to(p(i + 1));
                i += 3;
            }
            Some("Q") => {
                out.quad_to(p(i + 1), p(i + 3));
                i += 5;
            }
            Some("C") => {
                out.curve_to(p(i + 1), p(i + 3), p(i + 5));
                i += 7;
            }
            Some("Z") => {
                out.close_path();
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

fn rule(v: &Json) -> Fill {
    if v.as_str() == Some("evenodd") { Fill::EvenOdd } else { Fill::NonZero }
}

/// Paint `ops` into a `width` × `height` RGBA buffer.
pub(crate) fn paint(width: u32, height: u32, ops: &[Json]) -> Vec<u8> {
    let (w, h) = (width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(w, h);
    renderer.render(
        |scene| {
            let mut layers = 0usize;
            for op in ops {
                let Some(parts) = op.as_array() else { continue };
                let alpha = || parts.get(2).and_then(Json::as_f64).unwrap_or(1.0) as f32;
                match parts.first().and_then(Json::as_str) {
                    // ["fill", paint, alpha, rule, path]
                    Some("fill") => {
                        let b = brush(&parts[1], alpha());
                        let shape = path(&parts[4]);
                        match &b {
                            Brush::Gradient(g) => scene.fill(rule(&parts[3]), Affine::IDENTITY, g, None, &shape, AntiAliasing::Enabled),
                            Brush::Solid(c) => scene.fill(rule(&parts[3]), Affine::IDENTITY, *c, None, &shape, AntiAliasing::Enabled),
                            _ => {}
                        }
                    }
                    // ["stroke", paint, alpha, width, cap, join, miter, path]
                    Some("stroke") => {
                        let b = brush(&parts[1], alpha());
                        let cap = match parts[4].as_str() {
                            Some("round") => Cap::Round,
                            Some("square") => Cap::Square,
                            _ => Cap::Butt,
                        };
                        let join = match parts[5].as_str() {
                            Some("round") => Join::Round,
                            Some("bevel") => Join::Bevel,
                            _ => Join::Miter,
                        };
                        let stroke = Stroke::new(num(&parts[3]).max(0.0)).with_caps(cap).with_join(join).with_miter_limit(num(&parts[6]).max(1.0));
                        let shape = path(&parts[7]);
                        match &b {
                            Brush::Gradient(g) => scene.stroke(&stroke, Affine::IDENTITY, g, None, &shape, AntiAliasing::Enabled),
                            Brush::Solid(c) => scene.stroke(&stroke, Affine::IDENTITY, *c, None, &shape, AntiAliasing::Enabled),
                            _ => {}
                        }
                    }
                    // ["clear", path]: what it covers becomes transparent.
                    Some("clear") => {
                        let shape = path(&parts[1]);
                        scene.push_layer(Fill::NonZero, BlendMode::new(Mix::Normal, Compose::Clear), 1.0, Affine::IDENTITY, &shape, None, None);
                        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::BLACK, None, &shape, AntiAliasing::Enabled);
                        scene.pop_layer();
                    }
                    // ["clip", rule, path] until the matching ["unclip"].
                    Some("clip") => {
                        scene.push_clip_layer(rule(&parts[1]), Affine::IDENTITY, &path(&parts[2]));
                        layers += 1;
                    }
                    Some("unclip") if layers > 0 => {
                        scene.pop_layer();
                        layers -= 1;
                    }
                    _ => {}
                }
            }
            for _ in 0..layers {
                scene.pop_layer();
            }
        },
        &mut pixels,
    );
    pixels
}

/// The canvas `node` shows `pixels` from now on.
pub(crate) fn show(doc: &mut blitz_dom::BaseDocument, node: blitz_dom::NodeId, width: u32, height: u32, pixels: Vec<u8>) {
    let (w, h) = (width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
    let Some(n) = doc.get_node_mut(node) else { return };
    let Some(element) = n.element_data_mut() else { return };
    element.special_data = SpecialElementData::Image(Box::new(ImageData::Raster(RasterImageData::new(w, h, Arc::new(pixels)))));
    n.clear_layout_cache();
}

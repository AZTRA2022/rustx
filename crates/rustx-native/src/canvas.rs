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
use kurbo::Rect;
use kurbo::{Affine, BezPath, Cap, Join, Point, Stroke};
use peniko::{
    BlendMode, Brush, Color, ColorStop, Compose, Fill, Gradient, ImageAlphaType, ImageBrush,
    ImageFormat, ImageQuality, ImageSampler, Mix,
};

/// A picture a drawing reads from: an `<img>`, another canvas, or the
/// pixels of an `ImageData`, as straight-alpha RGBA.
#[derive(Clone)]
pub(crate) struct Source {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

fn image_brush(src: &Source, smooth: bool) -> ImageBrush {
    ImageBrush {
        image: peniko::ImageData {
            data: peniko::Blob::new(src.rgba.clone()),
            format: ImageFormat::Rgba8,
            width: src.width,
            height: src.height,
            alpha_type: ImageAlphaType::Alpha,
        },
        sampler: ImageSampler {
            x_extend: peniko::Extend::Pad,
            y_extend: peniko::Extend::Pad,
            quality: if smooth {
                ImageQuality::Medium
            } else {
                ImageQuality::Low
            },
            alpha: 1.0,
        },
    }
}
use serde_json::Value as Json;

/// The largest canvas painted, per side: a bigger one is a mistake, not a
/// picture, and its buffer would be most of the budget.
const MAX_SIDE: u32 = 4096;

fn num(v: &Json) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn color(v: &Json, alpha: f32) -> Color {
    let parsed = v
        .as_str()
        .and_then(|s| peniko::color::parse_color(s).ok())
        .map(|c| c.to_alpha_color())
        .unwrap_or(Color::BLACK);
    parsed.multiply_alpha(alpha)
}

/// A paint: a CSS color, or `["lin", x0, y0, x1, y1, [[offset, color], …]]`
/// / `["rad", x0, y0, r0, x1, y1, r1, stops]`.
fn brush(v: &Json, alpha: f32) -> Brush {
    let Some(parts) = v.as_array() else {
        return Brush::Solid(color(v, alpha));
    };
    let stops = |at: usize| -> Vec<ColorStop> {
        parts
            .get(at)
            .and_then(Json::as_array)
            .map(|s| {
                s.iter()
                    .filter_map(|stop| {
                        let stop = stop.as_array()?;
                        Some(ColorStop::from((
                            num(stop.first()?) as f32,
                            color(stop.get(1)?, alpha),
                        )))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    match parts.first().and_then(Json::as_str) {
        Some("lin") => Brush::Gradient(
            Gradient::new_linear(
                Point::new(num(&parts[1]), num(&parts[2])),
                Point::new(num(&parts[3]), num(&parts[4])),
            )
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
    let Some(items) = v.as_array() else {
        return out;
    };
    let mut i = 0;
    let p = |at: usize| {
        Point::new(
            items.get(at).map(num).unwrap_or(0.0),
            items.get(at + 1).map(num).unwrap_or(0.0),
        )
    };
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
    if v.as_str() == Some("evenodd") {
        Fill::EvenOdd
    } else {
        Fill::NonZero
    }
}

/// Paint `ops` into a `width` × `height` RGBA buffer (straight alpha, as
/// `getImageData` and `<img>` pixels are), reading pictures from `sources`.
pub(crate) fn paint(width: u32, height: u32, ops: &[Json], sources: &[Option<Source>]) -> Vec<u8> {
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
                            Brush::Gradient(g) => scene.fill(
                                rule(&parts[3]),
                                Affine::IDENTITY,
                                g,
                                None,
                                &shape,
                                AntiAliasing::Enabled,
                            ),
                            Brush::Solid(c) => scene.fill(
                                rule(&parts[3]),
                                Affine::IDENTITY,
                                *c,
                                None,
                                &shape,
                                AntiAliasing::Enabled,
                            ),
                            _ => {}
                        }
                    }
                    // ["text", paint, alpha, mode, line width, text, x, y,
                    //  font, align, baseline, [a b c d e f], max width]
                    Some("text") => {
                        let paint = match brush(&parts[1], alpha()) {
                            Brush::Solid(c) => anyrender::Paint::Solid(c),
                            Brush::Gradient(g) => anyrender::Paint::Gradient(g),
                            _ => continue,
                        };
                        let text = parts.get(5).and_then(Json::as_str).unwrap_or("");
                        let font = crate::text::Font::parse(
                            parts
                                .get(8)
                                .and_then(Json::as_str)
                                .unwrap_or("10px sans-serif"),
                        );
                        let layout = crate::text::layout(text, &font, 1.0, None);
                        let (ascent, descent, baseline) = crate::text::metrics(&layout);
                        let width = layout.width() as f64;
                        let max = parts.get(12).and_then(Json::as_f64).filter(|m| *m > 0.0);
                        let squeeze = max.map_or(1.0, |m| (m / width.max(1e-6)).min(1.0));
                        let dx = match parts.get(9).and_then(Json::as_str).unwrap_or("start") {
                            "center" => -width * squeeze / 2.0,
                            "right" | "end" => -width * squeeze,
                            _ => 0.0,
                        };
                        let (ascent, descent, baseline) =
                            (ascent as f64, descent as f64, baseline as f64);
                        let dy = match parts.get(10).and_then(Json::as_str).unwrap_or("alphabetic")
                        {
                            "top" | "hanging" => -baseline + ascent,
                            "middle" => -baseline + (ascent - descent) / 2.0,
                            "bottom" | "ideographic" => -baseline - descent,
                            _ => -baseline,
                        };
                        let m: Vec<f64> = parts
                            .get(11)
                            .and_then(Json::as_array)
                            .map(|a| a.iter().map(num).collect())
                            .unwrap_or_default();
                        let matrix = if m.len() == 6 {
                            Affine::new([m[0], m[1], m[2], m[3], m[4], m[5]])
                        } else {
                            Affine::IDENTITY
                        };
                        let at = matrix
                            * Affine::translate((num(&parts[6]), num(&parts[7])))
                            * Affine::scale_non_uniform(squeeze, 1.0)
                            * Affine::translate((dx / squeeze, dy));
                        if parts.get(3).and_then(Json::as_str) == Some("stroke") {
                            let stroke = Stroke::new(num(&parts[4]).max(0.0));
                            crate::text::draw(scene, &layout, at, &paint, Some(&stroke));
                        } else {
                            crate::text::draw(scene, &layout, at, &paint, None);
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
                        let stroke = Stroke::new(num(&parts[3]).max(0.0))
                            .with_caps(cap)
                            .with_join(join)
                            .with_miter_limit(num(&parts[6]).max(1.0));
                        let shape = path(&parts[7]);
                        match &b {
                            Brush::Gradient(g) => scene.stroke(
                                &stroke,
                                Affine::IDENTITY,
                                g,
                                None,
                                &shape,
                                AntiAliasing::Enabled,
                            ),
                            Brush::Solid(c) => scene.stroke(
                                &stroke,
                                Affine::IDENTITY,
                                *c,
                                None,
                                &shape,
                                AntiAliasing::Enabled,
                            ),
                            _ => {}
                        }
                    }
                    // ["image", source, alpha, smooth, copy, [a,b,c,d,e,f], sx, sy, sw, sh, dx, dy, dw, dh]:
                    // `drawImage`, or with `copy` `putImageData` (which replaces
                    // the pixels it covers, alpha included).
                    Some("image") => {
                        let Some(Some(src)) = parts
                            .get(1)
                            .and_then(Json::as_u64)
                            .and_then(|i| sources.get(i as usize))
                        else {
                            continue;
                        };
                        let n = |i: usize| parts.get(i).map(num).unwrap_or(0.0);
                        let m = parts
                            .get(5)
                            .and_then(Json::as_array)
                            .map(|m| [0, 1, 2, 3, 4, 5].map(|i| m.get(i).map(num).unwrap_or(0.0)))
                            .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                        let (sx, sy, sw, sh, dx, dy, dw, dh) =
                            (n(6), n(7), n(8), n(9), n(10), n(11), n(12), n(13));
                        if sw == 0.0 || sh == 0.0 || dw == 0.0 || dh == 0.0 {
                            continue;
                        }
                        let place = Affine::new(m)
                            * Affine::translate((dx, dy))
                            * Affine::scale_non_uniform(dw / sw, dh / sh)
                            * Affine::translate((-sx, -sy));
                        let mut brush =
                            image_brush(src, parts.get(3).and_then(Json::as_bool).unwrap_or(true));
                        brush.sampler.alpha = alpha();
                        let area = Rect::new(sx, sy, sx + sw, sy + sh);
                        if parts.get(4).and_then(Json::as_bool).unwrap_or(false) {
                            let covered = place.transform_rect_bbox(area);
                            scene.push_layer(
                                Fill::NonZero,
                                BlendMode::new(Mix::Normal, Compose::Copy),
                                1.0,
                                Affine::IDENTITY,
                                &covered,
                                None,
                                None,
                            );
                            scene.fill(
                                Fill::NonZero,
                                place,
                                brush.as_ref(),
                                None,
                                &area,
                                AntiAliasing::Disabled,
                            );
                            scene.pop_layer();
                        } else {
                            scene.fill(
                                Fill::NonZero,
                                place,
                                brush.as_ref(),
                                None,
                                &area,
                                AntiAliasing::Enabled,
                            );
                        }
                    }
                    // ["clear", path]: what it covers becomes transparent.
                    Some("clear") => {
                        let shape = path(&parts[1]);
                        scene.push_layer(
                            Fill::NonZero,
                            BlendMode::new(Mix::Normal, Compose::Clear),
                            1.0,
                            Affine::IDENTITY,
                            &shape,
                            None,
                            None,
                        );
                        scene.fill(
                            Fill::NonZero,
                            Affine::IDENTITY,
                            Color::BLACK,
                            None,
                            &shape,
                            AntiAliasing::Enabled,
                        );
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
    unpremultiply(&mut pixels);
    pixels
}

/// Vello writes premultiplied alpha; a canvas's pixels are straight.
fn unpremultiply(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a != 0 && a != 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// The size of the picture `node` shows, once it is decoded.
pub(crate) fn size_of(
    doc: &blitz_dom::BaseDocument,
    node: blitz_dom::NodeId,
) -> Option<(u32, u32)> {
    match &doc.get_node(node)?.element_data()?.special_data {
        SpecialElementData::Image(image) => match &**image {
            ImageData::Raster(r) => Some((r.width, r.height)),
            _ => None,
        },
        _ => None,
    }
}

/// The pixels `node` shows (an `<img>` or a canvas), to draw from.
pub(crate) fn source_of(doc: &blitz_dom::BaseDocument, node: blitz_dom::NodeId) -> Option<Source> {
    let element = doc.get_node(node)?.element_data()?;
    match &element.special_data {
        SpecialElementData::Image(image) => match &**image {
            ImageData::Raster(r) => Some(Source {
                width: r.width,
                height: r.height,
                rgba: Arc::new(r.data.as_ref().to_vec()),
            }),
            _ => None,
        },
        _ => None,
    }
}

/// `w` × `h` pixels at (`x`, `y`) of what `node` shows, transparent outside it.
pub(crate) fn read(
    doc: &blitz_dom::BaseDocument,
    node: blitz_dom::NodeId,
    x: i64,
    y: i64,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    let Some(src) = source_of(doc, node) else {
        return out;
    };
    for row in 0..h as i64 {
        let sy = y + row;
        if sy < 0 || sy >= src.height as i64 {
            continue;
        }
        for col in 0..w as i64 {
            let sx = x + col;
            if sx < 0 || sx >= src.width as i64 {
                continue;
            }
            let from = ((sy as usize) * src.width as usize + sx as usize) * 4;
            let to = ((row as usize) * w as usize + col as usize) * 4;
            out[to..to + 4].copy_from_slice(&src.rgba[from..from + 4]);
        }
    }
    out
}

/// The canvas `node` shows `pixels` from now on.
pub(crate) fn show(
    doc: &mut blitz_dom::BaseDocument,
    node: blitz_dom::NodeId,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
) {
    let (w, h) = (width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
    let Some(n) = doc.get_node_mut(node) else {
        return;
    };
    let Some(element) = n.element_data_mut() else {
        return;
    };
    element.special_data = SpecialElementData::Image(Box::new(ImageData::Raster(
        RasterImageData::new(w, h, Arc::new(pixels)),
    )));
    n.clear_layout_cache();
}

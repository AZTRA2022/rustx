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
fn brush(v: &Json, alpha: f32, sources: &[Option<Source>]) -> Brush {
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
        // ["con", x, y, start angle, stops]: `createConicGradient`, from
        // the angle clockwise (canvas space), a whole turn.
        Some("con") => {
            let start = num(&parts[3]) as f32;
            Brush::Gradient(
                Gradient::new_sweep(
                    Point::new(num(&parts[1]), num(&parts[2])),
                    start,
                    start + std::f32::consts::TAU,
                )
                .with_stops(stops(4).as_slice()),
            )
        }
        // ["pat", source, repetition, [a b c d e f]]: `createPattern`.
        Some("pat") => {
            let Some(Some(src)) = parts
                .get(1)
                .and_then(Json::as_u64)
                .and_then(|i| sources.get(i as usize))
            else {
                return Brush::Solid(Color::TRANSPARENT);
            };
            let mut b = image_brush(src, true);
            let rep = parts.get(2).and_then(Json::as_str).unwrap_or("repeat");
            b.sampler.x_extend = if matches!(rep, "repeat" | "repeat-x") {
                peniko::Extend::Repeat
            } else {
                peniko::Extend::Pad
            };
            b.sampler.y_extend = if matches!(rep, "repeat" | "repeat-y") {
                peniko::Extend::Repeat
            } else {
                peniko::Extend::Pad
            };
            b.sampler.alpha = alpha;
            Brush::Image(b)
        }
        _ => Brush::Solid(Color::BLACK),
    }
}

/// Where a pattern's picture sits: the transform of the fill that uses it.
fn brush_transform(v: &Json) -> Option<Affine> {
    let m = v.as_array()?.get(3)?.as_array()?;
    (m.len() == 6).then(|| Affine::new([0, 1, 2, 3, 4, 5].map(|i| num(&m[i]))))
}

/// `globalCompositeOperation`.
fn composite(op: &str) -> BlendMode {
    let mix = |m| BlendMode::new(m, Compose::SrcOver);
    let compose = |c| BlendMode::new(Mix::Normal, c);
    match op {
        "source-in" => compose(Compose::SrcIn),
        "source-out" => compose(Compose::SrcOut),
        "source-atop" => compose(Compose::SrcAtop),
        "destination-over" => compose(Compose::DestOver),
        "destination-in" => compose(Compose::DestIn),
        "destination-out" => compose(Compose::DestOut),
        "destination-atop" => compose(Compose::DestAtop),
        "lighter" => compose(Compose::Plus),
        "copy" => compose(Compose::Copy),
        "xor" => compose(Compose::Xor),
        "multiply" => mix(Mix::Multiply),
        "screen" => mix(Mix::Screen),
        "overlay" => mix(Mix::Overlay),
        "darken" => mix(Mix::Darken),
        "lighten" => mix(Mix::Lighten),
        "color-dodge" => mix(Mix::ColorDodge),
        "color-burn" => mix(Mix::ColorBurn),
        "hard-light" => mix(Mix::HardLight),
        "soft-light" => mix(Mix::SoftLight),
        "difference" => mix(Mix::Difference),
        "exclusion" => mix(Mix::Exclusion),
        "hue" => mix(Mix::Hue),
        "saturation" => mix(Mix::Saturation),
        "color" => mix(Mix::Color),
        "luminosity" => mix(Mix::Luminosity),
        _ => BlendMode::default(),
    }
}

/// The shadows' state (`shadowBlur`, `shadowColor`, `shadowOffsetX/Y`).
#[derive(Clone, Copy)]
struct Shadow {
    blur: f64,
    color: Color,
    dx: f64,
    dy: f64,
}

impl Shadow {
    fn drawn(&self) -> bool {
        self.color.components[3] > 0.0 && (self.blur > 0.0 || self.dx != 0.0 || self.dy != 0.0)
    }
}

/// The shadow of one drawing `op`: its pixels alone, their alpha blurred
/// (σ = `shadowBlur` / 2), in the shadow's colour, as a picture to put
/// under it, moved by the offsets.
fn shadow_of(op: &Json, w: u32, h: u32, sources: &[Option<Source>], s: Shadow) -> ImageBrush {
    let alone = paint(w, h, std::slice::from_ref(op), sources);
    let mut alpha: Vec<[f32; 4]> = alone
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| [0.0, 0.0, 0.0, p[3] as f32 / 255.0])
        .collect();
    anyrender_vello_cpu::backdrop::blur_pixels(
        &mut alpha,
        w as usize,
        h as usize,
        s.blur / 2.0,
        s.blur / 2.0,
    );
    let [r, g, b, a] = s.color.components;
    let rgba: Vec<u8> = alpha
        .iter()
        .flat_map(|p| {
            let k = p[3] * a;
            [r * k, g * k, b * k, k].map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
        })
        .collect();
    ImageBrush {
        image: peniko::ImageData {
            data: peniko::Blob::new(Arc::new(rgba)),
            format: ImageFormat::Rgba8,
            width: w,
            height: h,
            alpha_type: ImageAlphaType::AlphaPremultiplied,
        },
        sampler: ImageSampler {
            x_extend: peniko::Extend::Pad,
            y_extend: peniko::Extend::Pad,
            quality: ImageQuality::Low,
            alpha: 1.0,
        },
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
            let whole = Rect::new(0.0, 0.0, w as f64, h as f64);
            let mut blend = BlendMode::default();
            let mut shadow = Shadow {
                blur: 0.0,
                color: Color::TRANSPARENT,
                dx: 0.0,
                dy: 0.0,
            };
            // The layer the last drawing was composited through, closed
            // before the next command (a drawing arm may `continue`).
            let mut composited = false;
            for op in ops {
                if std::mem::take(&mut composited) {
                    scene.pop_layer();
                }
                let Some(parts) = op.as_array() else { continue };
                let alpha = || parts.get(2).and_then(Json::as_f64).unwrap_or(1.0) as f32;
                let kind = parts.first().and_then(Json::as_str);
                // ["fx", composite, blur, colour, dx, dy]
                if kind == Some("fx") {
                    blend = composite(parts.get(1).and_then(Json::as_str).unwrap_or(""));
                    shadow = Shadow {
                        blur: parts.get(2).map(num).unwrap_or(0.0).max(0.0),
                        color: parts
                            .get(3)
                            .map(|c| color(c, 1.0))
                            .unwrap_or(Color::TRANSPARENT),
                        dx: parts.get(4).map(num).unwrap_or(0.0),
                        dy: parts.get(5).map(num).unwrap_or(0.0),
                    };
                    continue;
                }
                let copy =
                    kind == Some("image") && parts.get(4).and_then(Json::as_bool) == Some(true);
                if matches!(kind, Some("fill" | "stroke" | "text" | "image")) && !copy {
                    if blend != BlendMode::default() {
                        scene.push_layer(
                            Fill::NonZero,
                            blend,
                            1.0,
                            Affine::IDENTITY,
                            &whole,
                            None,
                            None,
                        );
                        composited = true;
                    }
                    if shadow.drawn() {
                        let picture = shadow_of(op, w, h, sources, shadow);
                        scene.fill(
                            Fill::NonZero,
                            Affine::IDENTITY,
                            picture.as_ref(),
                            Some(Affine::translate((shadow.dx, shadow.dy))),
                            &whole,
                            AntiAliasing::Enabled,
                        );
                    }
                }
                match kind {
                    // ["fill", paint, alpha, rule, path]
                    Some("fill") => {
                        let b = brush(&parts[1], alpha(), sources);
                        let shape = path(&parts[4]);
                        match &b {
                            Brush::Image(img) => scene.fill(
                                rule(&parts[3]),
                                Affine::IDENTITY,
                                img.as_ref(),
                                brush_transform(&parts[1]),
                                &shape,
                                AntiAliasing::Enabled,
                            ),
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
                        }
                    }
                    // ["text", paint, alpha, mode, line width, text, x, y,
                    //  font, align, baseline, [a b c d e f], max width]
                    Some("text") => {
                        let paint = match brush(&parts[1], alpha(), sources) {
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
                        let b = brush(&parts[1], alpha(), sources);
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
                            Brush::Image(img) => scene.stroke(
                                &stroke,
                                Affine::IDENTITY,
                                img.as_ref(),
                                brush_transform(&parts[1]),
                                &shape,
                                AntiAliasing::Enabled,
                            ),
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
            if composited {
                scene.pop_layer();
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

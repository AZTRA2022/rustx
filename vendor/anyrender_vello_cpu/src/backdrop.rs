//! rustx: `backdrop-filter`, what the page drew behind a box, filtered,
//! painted as the first thing inside the box. Shared by rustx's two engines
//! (rustx-native on Blitz, rustx-view), which both paint through this crate.
//!
//! Neither painter does it (Vello on the processor draws the whole scene at
//! the end, so what is behind a layer does not exist yet when it is pushed;
//! the GPU painter drops it too). The recording does know: everything before
//! the box's layer is what is behind it. So, once per recorded frame, before
//! either painter sees the scene: that part is drawn on its own, the box's
//! filters are applied to it here (`blur`, `saturate`, `brightness`, and
//! the colour ones), and the result is put in the scene as a picture
//! filling the box's shape.
//!
//! `url(#liquid-glass)` in the list (Blitz passes it on as a displacement)
//! bends what is behind near the edges, as thick glass does, splits the
//! colours a little there and lights the rim.
//!
//! A picture is kept while what is behind it, its place and its filters stay
//! the same, so a still page costs nothing more, and the damage tracker sees
//! the same scene as the frame before.

use std::sync::{Arc, Mutex};

use anyrender::Paint;
use anyrender::filters::color_transformation::ColorMatrix;
use anyrender::filters::component_transfer::{ComponentTransferFilter, TransferFunction};
use anyrender::filters::{Filter, FilterEffect};
use anyrender::recording::{FillCommand, RenderCommand, Scene};
use anyrender::{AntiAliasing, ImageRenderer, PaintScene};
use kurbo::{Affine, BezPath, Rect, Shape};
use peniko::{ImageAlphaType, ImageBrush, ImageData, ImageFormat, ImageQuality, ImageSampler};

struct Kept {
    behind: Vec<RenderCommand>,
    shape: BezPath,
    filter: Arc<Filter>,
    image: ImageBrush,
}

/// The pictures of the last frame, in the order of their boxes.
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

/// Replace each box's `backdrop_filter` in `scene` by the picture it makes.
pub fn resolve(scene: &mut Scene, width: u32, height: u32) {
    let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
    let wanted = scene
        .commands
        .iter()
        .any(|c| matches!(c, RenderCommand::PushLayer(layer) if layer.backdrop_filter.is_some()));
    if !wanted {
        kept.clear();
        return;
    }
    let window = Rect::new(0.0, 0.0, width as f64, height as f64);
    let old = std::mem::take(&mut *kept);
    let mut i = 0;
    while i < scene.commands.len() {
        let RenderCommand::PushLayer(layer) = &mut scene.commands[i] else {
            i += 1;
            continue;
        };
        let Some(filter) = layer.backdrop_filter.take() else {
            i += 1;
            continue;
        };
        let (transform, clip) = (layer.transform, layer.clip.clone());
        // Blitz says the box's own shape (its rounded corners) right after,
        // as a clip with nothing in it.
        let shape = match (scene.commands.get(i + 1), scene.commands.get(i + 2)) {
            (Some(RenderCommand::PushClipLayer(c)), Some(RenderCommand::PopLayer)) => {
                let shape = c.transform * c.clip.clone();
                scene.commands.drain(i + 1..i + 3);
                shape
            }
            _ => transform * clip,
        };
        let at = shape.bounding_box().intersect(window);
        if at.width() < 1.0 || at.height() < 1.0 {
            i += 1;
            continue;
        }
        let scale = transform.determinant().abs().sqrt().max(f64::EPSILON);
        let behind = &scene.commands[..i];
        let image = match old
            .iter()
            .find(|k| k.shape == shape && *k.filter == *filter && k.behind.as_slice() == behind)
        {
            Some(k) => k.image.clone(),
            None => picture(behind, at, window, &shape, &filter, scale),
        };
        kept.push(Kept {
            behind: behind.to_vec(),
            shape: shape.clone(),
            filter,
            image: image.clone(),
        });
        let at = at.expand();
        scene.commands.insert(
            i + 1,
            RenderCommand::Fill(FillCommand {
                fill: peniko::Fill::NonZero,
                transform: Affine::IDENTITY,
                brush: Paint::Image(image),
                brush_transform: Some(Affine::translate((at.x0, at.y0))),
                shape,
                anti_aliasing: AntiAliasing::Enabled,
            }),
        );
        i += 2;
    }
}

/// RGBA, premultiplied, as floats: what the filters work on.
struct Pixels {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

/// What is behind `at`, filtered: a picture of `at`'s size (whole pixels).
fn picture(
    behind: &[RenderCommand],
    at: Rect,
    window: Rect,
    shape: &BezPath,
    filter: &Filter,
    scale: f64,
) -> ImageBrush {
    let margin = filter
        .nodes()
        .iter()
        .map(|n| match &n.effect {
            FilterEffect::GaussianBlur(b) => 3.0 * b.std_deviation_x.max(b.std_deviation_y) as f64,
            FilterEffect::DisplacementMap(d) => d.scale as f64 * 2.5,
            _ => 0.0,
        })
        .sum::<f64>()
        * scale;
    let at = at.expand();
    let region = at
        .inflate(margin.ceil(), margin.ceil())
        .intersect(window)
        .expand();
    let mut pixels = raster(behind, region);
    for node in filter.nodes() {
        match &node.effect {
            FilterEffect::GaussianBlur(b) => blur(
                &mut pixels,
                b.std_deviation_x as f64 * scale,
                b.std_deviation_y as f64 * scale,
            ),
            FilterEffect::ColorMatrix(m) => color_matrix(&mut pixels, m),
            FilterEffect::ComponentTransfer(t) => transfer(&mut pixels, t),
            FilterEffect::DisplacementMap(d) => {
                lens(&mut pixels, region, shape, d.scale as f64 * scale)
            }
            _ => {}
        }
    }
    // Cut to the box.
    let (x0, y0) = ((at.x0 - region.x0) as usize, (at.y0 - region.y0) as usize);
    let (w, h) = (at.width() as usize, at.height() as usize);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = (y0 + y).min(pixels.h - 1) * pixels.w;
        for x in 0..w {
            let p = pixels.px[row + (x0 + x).min(pixels.w - 1)];
            rgba.extend(p.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
        }
    }
    ImageBrush {
        image: ImageData {
            data: peniko::Blob::new(Arc::new(rgba)),
            format: ImageFormat::Rgba8,
            width: w as u32,
            height: h as u32,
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

/// `behind` drawn into `region` (the layers it leaves open are closed).
fn raster(behind: &[RenderCommand], region: Rect) -> Pixels {
    let (w, h) = (region.width() as usize, region.height() as usize);
    let open = behind
        .iter()
        .map(|c| match c {
            RenderCommand::PushLayer(_)
            | RenderCommand::PushClipLayer(_)
            | RenderCommand::PushMaskLayer(_) => 1i64,
            RenderCommand::PopLayer => -1,
            _ => 0,
        })
        .sum::<i64>()
        .max(0) as usize;
    let mut commands = behind.to_vec();
    commands.extend(std::iter::repeat_n(RenderCommand::PopLayer, open));
    let scene = Scene {
        tolerance: 0.1,
        commands,
    };
    let mut bytes = vec![0u8; w * h * 4];
    let mut renderer = crate::VelloCpuImageRenderer::new(w as u32, h as u32);
    renderer.render(
        |p| scene.replay(p, Affine::translate((-region.x0, -region.y0))),
        &mut bytes,
    );
    Pixels {
        w,
        h,
        px: bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| [c[0], c[1], c[2], c[3]].map(|v| v as f32 / 255.0))
            .collect(),
    }
}

/// [`blur`] on bare pixels (premultiplied RGBA, `w` × `h`), for the canvas's shadows.
pub fn blur_pixels(px: &mut Vec<[f32; 4]>, w: usize, h: usize, sx: f64, sy: f64) {
    let mut p = Pixels {
        w,
        h,
        px: std::mem::take(px),
    };
    blur(&mut p, sx, sy);
    *px = p.px;
}

/// A Gaussian blur, as three box blurs each way (within a few percent of
/// the true curve). Past the edge, the edge pixel repeats.
fn blur(p: &mut Pixels, sx: f64, sy: f64) {
    for (sigma, horizontal) in [(sx, true), (sy, false)] {
        if sigma < 0.5 {
            continue;
        }
        for r in boxes(sigma) {
            box_pass(p, r, horizontal);
        }
    }
}

/// The radii of three box blurs that add up to a Gaussian of `sigma`
/// (W3C filter effects, feGaussianBlur).
fn boxes(sigma: f64) -> [usize; 3] {
    let d = (sigma * 3.0 * (2.0 * std::f64::consts::PI).sqrt() / 4.0 + 0.5).floor() as usize;
    let r = d / 2;
    if d % 2 == 1 {
        [r, r, r]
    } else {
        [r, r.saturating_sub(1), r]
    }
}

fn box_pass(p: &mut Pixels, r: usize, horizontal: bool) {
    if r == 0 {
        return;
    }
    let (len, lines) = if horizontal { (p.w, p.h) } else { (p.h, p.w) };
    let at = |line: usize, i: usize| {
        if horizontal {
            line * p.w + i
        } else {
            i * p.w + line
        }
    };
    let n = (2 * r + 1) as f32;
    let mut line_px = vec![[0f32; 4]; len];
    for line in 0..lines {
        for (i, slot) in line_px.iter_mut().enumerate() {
            *slot = p.px[at(line, i)];
        }
        let get = |i: isize| line_px[i.clamp(0, len as isize - 1) as usize];
        let mut sum = [0f32; 4];
        for i in -(r as isize)..=(r as isize) {
            let v = get(i);
            for c in 0..4 {
                sum[c] += v[c];
            }
        }
        for i in 0..len {
            p.px[at(line, i)] = sum.map(|s| s / n);
            let (add, sub) = (
                get(i as isize + r as isize + 1),
                get(i as isize - r as isize),
            );
            for c in 0..4 {
                sum[c] += add[c] - sub[c];
            }
        }
    }
}

/// `saturate`, `grayscale`, `sepia`, `hue-rotate`, `contrast`, `opacity`.
fn color_matrix(p: &mut Pixels, m: &ColorMatrix) {
    let m = &m.0;
    for px in &mut p.px {
        let a = px[3];
        if a <= 0.0 {
            continue;
        }
        let [r, g, b] = [px[0] / a, px[1] / a, px[2] / a];
        let row = |k: usize| m[k] * r + m[k + 1] * g + m[k + 2] * b + m[k + 3] * a + m[k + 4];
        let na = row(15).clamp(0.0, 1.0);
        *px = [
            row(0).clamp(0.0, 1.0) * na,
            row(5).clamp(0.0, 1.0) * na,
            row(10).clamp(0.0, 1.0) * na,
            na,
        ];
    }
}

/// `brightness` and `contrast` (linear transfer functions).
fn transfer(p: &mut Pixels, t: &ComponentTransferFilter) {
    let f = |func: &TransferFunction, v: f32| match func {
        TransferFunction::Linear(l) => (l.slope * v + l.intercept).clamp(0.0, 1.0),
        _ => v,
    };
    for px in &mut p.px {
        let a = px[3];
        if a <= 0.0 {
            continue;
        }
        let na = f(&t.alpha_function, a);
        *px = [
            f(&t.red_function, px[0] / a) * na,
            f(&t.green_function, px[1] / a) * na,
            f(&t.blue_function, px[2] / a) * na,
            na,
        ];
    }
}

/// Thick glass: near the edge of `shape`, what is behind is seen bent
/// outwards (`depth` pixels at the very edge), red, green and blue each a
/// little apart, and the rim catches the light from above.
fn lens(p: &mut Pixels, region: Rect, shape: &BezPath, depth: f64) {
    if depth < 0.5 {
        return;
    }
    let (w, h) = (p.w, p.h);
    // How far inside the shape each pixel is, in pixels: 0 outside.
    let inside: Vec<bool> = coverage(shape, region, w, h)
        .iter()
        .map(|c| c[3] >= 0.5)
        .collect();
    let d = distance_inside(&inside, w, h);
    let deepest = d.iter().copied().fold(0.0f32, f32::max);
    if deepest <= 0.0 {
        return;
    }
    // The bevel: a band as wide as 2.2 depths (never past the middle of a
    // small shape), bending up to 2 depths at the edge, as thick glass.
    let band = (depth as f32 * 2.2).min(deepest * 0.9).max(1.0);
    let most = depth as f32 * 2.0;
    let at = |x: isize, y: isize| {
        d[(y.clamp(0, h as isize - 1) as usize) * w + x.clamp(0, w as isize - 1) as usize]
    };
    let source = std::mem::take(&mut p.px);
    let sample = |x: f32, y: f32, c: usize| bilinear(&source, w, h, x as f64, y as f64, c);
    let mut out = source.clone();
    for y in 0..h {
        for x in 0..w {
            let here = d[y * w + x];
            if here <= 0.0 || here >= band {
                continue;
            }
            let (xi, yi) = (x as isize, y as isize);
            // Uphill points inwards; what is seen comes from further out.
            let (gx, gy) = (
                (at(xi + 1, yi) - at(xi - 1, yi)) / 2.0,
                (at(xi, yi + 1) - at(xi, yi - 1)) / 2.0,
            );
            let len = (gx * gx + gy * gy).sqrt();
            let (nx, ny) = if len > 1e-4 {
                (gx / len, gy / len)
            } else {
                (0.0, 0.0)
            };
            // 1 on the edge, 0 a band in; the bend grows fast near the edge.
            let t = 1.0 - here / band;
            let bend = most * t * t.sqrt();
            let px = &mut out[y * w + x];
            for (c, spread) in [(0, 0.93f32), (1, 1.0), (2, 1.08)] {
                let k = bend * spread;
                px[c] = sample(x as f32 - nx * k, y as f32 - ny * k, c);
            }
            px[3] = sample(x as f32 - nx * bend, y as f32 - ny * bend, 3);
            // Light from the top left: a thin bright rim on the edge, and a
            // soft glow along the band, both stronger where it faces the light.
            let lit = (-(nx + ny) * std::f32::consts::FRAC_1_SQRT_2).max(0.0);
            let far = ((nx + ny) * std::f32::consts::FRAC_1_SQRT_2).max(0.0);
            let rim = (1.0 - (here - 0.5).max(0.0) / 1.5).clamp(0.0, 1.0)
                * (0.35 + 0.5 * lit + 0.25 * far);
            let glow = t.powi(3) * 0.12 * (0.5 + lit);
            let light = (rim + glow).min(0.9);
            for c in 0..3 {
                px[c] += (px[3] - px[c]) * light;
            }
        }
    }
    p.px = out;
}

/// The Euclidean distance from each pixel to the nearest one outside, by
/// Felzenszwalb and Huttenlocher's two passes of lower parabolas.
fn distance_inside(inside: &[bool], w: usize, h: usize) -> Vec<f32> {
    const FAR: f32 = 1e12;
    let mut f: Vec<f32> = inside.iter().map(|&i| if i { FAR } else { 0.0 }).collect();
    let mut line = Vec::new();
    for x in 0..w {
        line.clear();
        line.extend((0..h).map(|y| f[y * w + x]));
        for (y, v) in parabolas(&line).into_iter().enumerate() {
            f[y * w + x] = v;
        }
    }
    for y in 0..h {
        let row = parabolas(&f[y * w..(y + 1) * w]);
        f[y * w..(y + 1) * w].copy_from_slice(&row);
    }
    f.iter().map(|v| v.sqrt()).collect()
}

fn parabolas(f: &[f32]) -> Vec<f32> {
    let n = f.len();
    let mut out = vec![0.0; n];
    let (mut v, mut z) = (vec![0usize; n], vec![0.0f32; n + 1]);
    let mut k = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        loop {
            let p = v[k];
            let s =
                ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * (q as f32 - p as f32));
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            if s <= z[k] {
                // k == 0 and the new parabola is lower everywhere.
                v[0] = q;
                z[1] = f32::INFINITY;
                break;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
            break;
        }
    }
    k = 0;
    for (q, slot) in out.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f32 - p as f32;
        *slot = dq * dq + f[p];
    }
    out
}

/// How much of each pixel of `region` `shape` covers, as alpha only.
fn coverage(shape: &BezPath, region: Rect, w: usize, h: usize) -> Vec<[f32; 4]> {
    let mut bytes = vec![0u8; w * h * 4];
    let mut renderer = crate::VelloCpuImageRenderer::new(w as u32, h as u32);
    renderer.render(
        |p| {
            p.fill(
                peniko::Fill::NonZero,
                Affine::translate((-region.x0, -region.y0)),
                peniko::Color::WHITE,
                None,
                shape,
                AntiAliasing::Enabled,
            )
        },
        &mut bytes,
    );
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| [0.0, 0.0, 0.0, c[3] as f32 / 255.0])
        .collect()
}

fn bilinear(px: &[[f32; 4]], w: usize, h: usize, x: f64, y: f64, c: usize) -> f32 {
    let x = x.clamp(0.0, (w - 1) as f64);
    let y = y.clamp(0.0, (h - 1) as f64);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
    let v = |x: usize, y: usize| px[y * w + x][c];
    let top = v(x0, y0) * (1.0 - fx) + v(x1, y0) * fx;
    let bottom = v(x0, y1) * (1.0 - fx) + v(x1, y1) * fx;
    top * (1.0 - fy) + bottom * fy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_inside_is_euclidean() {
        // A 9x9 square inside 11x11: the middle is 5 from the outside.
        let (w, h) = (11, 11);
        let inside: Vec<bool> = (0..w * h)
            .map(|i| (1..10).contains(&(i % w)) && (1..10).contains(&(i / w)))
            .collect();
        let d = distance_inside(&inside, w, h);
        assert_eq!(d[0], 0.0);
        assert_eq!(d[w + 1], 1.0);
        assert_eq!(d[5 * w + 5], 5.0);
        assert_eq!(d[5 * w + 2], 2.0);
    }

    #[test]
    fn three_boxes_blur_like_a_gaussian() {
        // One white pixel in the middle of black: spread out, the total kept.
        let mut p = Pixels {
            w: 41,
            h: 1,
            px: vec![[0.0; 4]; 41],
        };
        p.px[20] = [1.0; 4];
        blur(&mut p, 4.0, 0.0);
        let total: f32 = p.px.iter().map(|v| v[0]).sum();
        assert!((total - 1.0).abs() < 1e-3, "{total}");
        assert!(p.px[20][0] > p.px[24][0] && p.px[24][0] > p.px[30][0]);
        assert!(p.px[20][0] < 0.2, "spread: {}", p.px[20][0]);
    }

    #[test]
    fn saturate_zero_is_grey() {
        let mut p = Pixels {
            w: 1,
            h: 1,
            px: vec![[1.0, 0.0, 0.0, 1.0]],
        };
        color_matrix(&mut p, &ColorMatrix::saturate(0.0));
        let [r, g, b, _] = p.px[0];
        assert!(
            (r - g).abs() < 1e-4 && (g - b).abs() < 1e-4,
            "{:?}",
            p.px[0]
        );
    }
}

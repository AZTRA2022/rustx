//! Paint only what changed.
//!
//! A frame's drawing is recorded (an `anyrender::Scene`: a list of plain
//! commands) and compared with the last frame's. Commands are compared from
//! both ends: what is the same at the start and at the end of both lists is
//! drawn the same, so only the commands in between can have changed pixels,
//! and only inside their bounds (old and new). That rectangle is all that is
//! rasterized and presented. A cursor blinking, a spinner turning, a counter
//! changing: a few hundred pixels instead of the whole window.
//!
//! Correct by construction for every pixel outside the rectangle: the same
//! commands, in the same order, touch it in both frames. Filters (blur,
//! drop shadows, backdrop filters) reach beyond the shape they are on, so
//! when a frame has any the rectangle grows by [`FILTER_REACH`].

use anyrender::recording::{RenderCommand, Scene};
use anyrender::{ImageRenderer, PaintScene};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use kurbo::{Affine, Rect, Shape};

/// How far a filter may move a pixel (CSS blur radii in the UI are below it).
const FILTER_REACH: f64 = 64.0;
/// Past this share of the window, the whole window is painted: one large
/// region costs as much, and the full path has no copy.
const FULL_SHARE: f64 = 0.6;

/// The window's area a command can touch, or `None` for no area (a pop).
fn bounds(command: &RenderCommand) -> Option<Rect> {
    let rect = match command {
        RenderCommand::PushLayer(c) => c.transform.transform_rect_bbox(c.clip.bounding_box()),
        RenderCommand::PushClipLayer(c) => c.transform.transform_rect_bbox(c.clip.bounding_box()),
        RenderCommand::PushMaskLayer(c) => c.transform.transform_rect_bbox(c.clip.bounding_box()),
        RenderCommand::PopLayer => return None,
        RenderCommand::Fill(c) => c.transform.transform_rect_bbox(c.shape.bounding_box()),
        RenderCommand::Stroke(c) => {
            let reach = c.style.width * c.style.miter_limit.max(1.0) / 2.0;
            c.transform.transform_rect_bbox(c.shape.bounding_box().inflate(reach, reach))
        }
        RenderCommand::GlyphRun(c) => {
            let size = c.font_size as f64;
            let mut area: Option<Rect> = None;
            for g in &c.glyphs {
                let (x, y) = (g.x as f64, g.y as f64);
                // A glyph's ink from its origin: ascent above, descent below,
                // and its advance (and a little overhang) to the right.
                let ink = Rect::new(x - size * 0.5, y - size * 1.3, x + size * 1.5, y + size * 0.6);
                area = Some(area.map_or(ink, |a| a.union(ink)));
            }
            let area = area?;
            let emboldened = area.inflate(c.embolden.x.abs() + 1.0, c.embolden.y.abs() + 1.0);
            let slanted = c.glyph_transform.map_or(emboldened, |t| {
                // A per-glyph slant moves ink by up to its shear times the size.
                let [_, b, cc, _, _, _] = t.as_coeffs();
                emboldened.inflate((b.abs() + cc.abs()) * size, (b.abs() + cc.abs()) * size)
            });
            c.transform.transform_rect_bbox(slanted)
        }
        RenderCommand::BoxShadow(c) => {
            let reach = c.spread.abs() + c.std_dev.abs() * 3.0 + 1.0;
            c.transform.transform_rect_bbox(c.box_shape.rect.inflate(reach, reach) + c.offset)
        }
    };
    // Antialiasing reaches one pixel past a shape's edge.
    Some(rect.inflate(2.0, 2.0))
}

fn has_filter(command: &RenderCommand) -> bool {
    matches!(command, RenderCommand::PushLayer(c) if c.filter.is_some() || c.backdrop_filter.is_some())
}

/// The commands of `scene` that can touch `area`: what is drawn wholly
/// outside it is left out, and so is a layer (push, contents, pop) whose clip
/// is. Rasterizing a small part then costs what is in it, not the whole
/// page's paths and glyphs.
fn cull(scene: &Scene, area: Rect) -> Scene {
    let mut out = Scene { tolerance: scene.tolerance, commands: Vec::new() };
    // Depth inside a layer being left out; 0 when none is.
    let mut skipping = 0usize;
    for command in &scene.commands {
        let is_push = matches!(
            command,
            RenderCommand::PushLayer(_) | RenderCommand::PushClipLayer(_) | RenderCommand::PushMaskLayer(_)
        );
        if skipping > 0 {
            if is_push {
                skipping += 1;
            } else if matches!(command, RenderCommand::PopLayer) {
                skipping -= 1;
            }
            continue;
        }
        let outside = bounds(command).is_some_and(|b| {
            let b = if has_filter(command) { b.inflate(FILTER_REACH, FILTER_REACH) } else { b };
            b.intersect(area).is_zero_area()
        });
        if outside {
            if is_push {
                skipping = 1;
            }
            continue;
        }
        out.commands.push(command.clone());
    }
    out
}

/// What changed from `old` to `new`, as one rectangle of the window: `None`
/// when nothing did.
pub(crate) fn changed(old: &Scene, new: &Scene, width: f64, height: f64) -> Option<Rect> {
    let (a, b) = (&old.commands, &new.commands);
    let mut start = 0;
    while start < a.len() && start < b.len() && a[start] == b[start] {
        start += 1;
    }
    if start == a.len() && start == b.len() {
        return None;
    }
    let mut end = 0;
    while end < a.len() - start && end < b.len() - start && a[a.len() - 1 - end] == b[b.len() - 1 - end] {
        end += 1;
    }
    let window = Rect::new(0.0, 0.0, width, height);
    let mut area: Option<Rect> = None;
    for command in a[start..a.len() - end].iter().chain(&b[start..b.len() - end]) {
        if let Some(r) = bounds(command) {
            area = Some(area.map_or(r, |a| a.union(r)));
        }
    }
    // Only pops changed: their layers' pixels are what the pushes bound,
    // which the comparison cannot pair up here; say everything.
    let mut area = area.unwrap_or(window);
    if a.iter().chain(b).any(has_filter) {
        area = area.inflate(FILTER_REACH, FILTER_REACH);
    }
    let area = area.intersect(window);
    if area.is_zero_area() {
        return None;
    }
    // Whole pixels, outward.
    Some(Rect::new(area.x0.floor(), area.y0.floor(), area.x1.ceil(), area.y1.ceil()))
}

/// The pixels of a frame, painted where they changed.
pub(crate) struct Painter {
    renderer: VelloCpuImageRenderer,
    previous: Option<Scene>,
    /// The region painted for the last frame, for buffers two frames old.
    last: Option<Rect>,
    /// The region's pixels, RGBA.
    pub region: Vec<u8>,
}

/// What [`Painter::paint`] did.
pub(crate) enum Painted {
    /// The same frame as the last: nothing to show.
    Nothing,
    /// This part of the window: `region` holds its pixels, row by row.
    Part(Rect),
    /// The whole window, into the buffer given; with what changed, when
    /// it was too much for a part (for the frame log).
    Whole(Option<Rect>),
}

impl Painter {
    pub fn new() -> Self {
        let mut renderer = VelloCpuImageRenderer::new(1, 1);
        // Text is most of a UI's pixels and repeats from frame to frame.
        renderer.set_glyph_caching(true);
        Self { renderer, previous: None, last: None, region: Vec::new() }
    }

    /// The window was resized or its buffer lost: the next frame is whole.
    pub fn forget(&mut self) {
        self.previous = None;
        self.last = None;
    }

    /// Paint `scene` (`width` × `height`). `age` is how many frames old the
    /// target buffer's content is (0: unknown); `whole` receives the full
    /// window when a part will not do.
    pub fn paint(&mut self, scene: Scene, width: u32, height: u32, age: u8, whole: &mut [u8]) -> Painted {
        let (w, h) = (width as f64, height as f64);
        let window = Rect::new(0.0, 0.0, w, h);
        let changed = match &self.previous {
            Some(previous) => changed(previous, &scene, w, h),
            None => Some(window),
        };
        // A buffer two frames old also lacks what changed the frame before.
        let area = match (age, changed, self.last) {
            (_, None, _) if age == 1 => {
                self.previous = Some(scene);
                return Painted::Nothing;
            }
            (1, Some(r), _) => Some(r),
            (2, Some(r), Some(last)) => Some(r.union(last)),
            (2, None, Some(last)) => Some(last),
            _ => None,
        };
        self.last = changed;
        let part = area.filter(|r| r.area() < window.area() * FULL_SHARE);
        match part {
            Some(r) => {
                let (rw, rh) = (r.width() as u32, r.height() as u32);
                self.renderer.resize(rw, rh);
                self.region.clear();
                self.region.resize((rw * rh * 4) as usize, 0);
                let shift = Affine::translate((-r.x0, -r.y0));
                let inside = cull(&scene, r);
                self.renderer.render(|p| inside.replay(p, shift), &mut self.region);
                self.renderer.reset();
                self.previous = Some(scene);
                Painted::Part(r)
            }
            None => {
                self.renderer.resize(width, height);
                self.renderer.render(|p| scene.replay(p, Affine::IDENTITY), whole);
                self.renderer.reset();
                self.previous = Some(scene);
                Painted::Whole(changed)
            }
        }
    }
}

/// A recording to paint into: the window's white, then the page.
pub(crate) fn record(width: u32, height: u32, draw: impl FnOnce(&mut Scene)) -> Scene {
    let mut scene = Scene::new();
    scene.fill(
        peniko::Fill::NonZero,
        Affine::IDENTITY,
        peniko::Color::WHITE,
        None,
        &Rect::new(0.0, 0.0, width as f64, height as f64),
        anyrender::AntiAliasing::Enabled,
    );
    draw(&mut scene);
    scene
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, color: peniko::Color) -> Scene {
        record(100, 100, |s| {
            s.fill(peniko::Fill::NonZero, Affine::IDENTITY, color, None, &Rect::new(x, 10.0, x + 10.0, 20.0), anyrender::AntiAliasing::Enabled);
            s.fill(peniko::Fill::NonZero, Affine::IDENTITY, peniko::Color::BLACK, None, &Rect::new(60.0, 60.0, 90.0, 90.0), anyrender::AntiAliasing::Enabled);
        })
    }

    #[test]
    fn only_what_moved_is_damaged() {
        let red = peniko::Color::from_rgb8(255, 0, 0);
        assert_eq!(changed(&square(10.0, red), &square(10.0, red), 100.0, 100.0), None, "same frame, nothing");
        let moved = changed(&square(10.0, red), &square(30.0, red), 100.0, 100.0).expect("a change");
        assert!(moved.contains(kurbo::Point::new(15.0, 15.0)) && moved.contains(kurbo::Point::new(35.0, 15.0)), "old and new place: {moved:?}");
        assert!(!moved.contains(kurbo::Point::new(75.0, 75.0)), "the black square did not change: {moved:?}");
    }

    #[test]
    fn a_partial_frame_has_the_pixels_of_a_whole_one() {
        let red = peniko::Color::from_rgb8(255, 0, 0);
        let mut painter = Painter::new();
        let mut whole = vec![0u8; 100 * 100 * 4];
        assert!(matches!(painter.paint(square(10.0, red), 100, 100, 0, &mut whole), Painted::Whole(_)));
        let Painted::Part(r) = painter.paint(square(30.0, red), 100, 100, 1, &mut whole) else { panic!("a part") };
        // Put the part in place, then compare with a whole frame of the same scene.
        let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
        for (row, line) in painter.region.chunks_exact(rw * 4).enumerate() {
            let at = ((y0 + row) * 100 + x0) * 4;
            whole[at..at + rw * 4].copy_from_slice(line);
        }
        let mut fresh = Painter::new();
        let mut expected = vec![0u8; 100 * 100 * 4];
        fresh.paint(square(30.0, red), 100, 100, 0, &mut expected);
        assert!(whole == expected, "the window after the part equals a whole repaint");
    }

    #[test]
    fn culling_keeps_what_touches_the_area_and_balanced_layers() {
        let scene = record(100, 100, |s| {
            s.push_clip_layer(peniko::Fill::NonZero, Affine::IDENTITY, &Rect::new(60.0, 60.0, 90.0, 90.0));
            s.fill(peniko::Fill::NonZero, Affine::IDENTITY, peniko::Color::BLACK, None, &Rect::new(60.0, 60.0, 90.0, 90.0), anyrender::AntiAliasing::Enabled);
            s.pop_layer();
            s.push_clip_layer(peniko::Fill::NonZero, Affine::IDENTITY, &Rect::new(0.0, 0.0, 50.0, 50.0));
            s.fill(peniko::Fill::NonZero, Affine::IDENTITY, peniko::Color::BLACK, None, &Rect::new(10.0, 10.0, 20.0, 20.0), anyrender::AntiAliasing::Enabled);
            s.fill(peniko::Fill::NonZero, Affine::IDENTITY, peniko::Color::BLACK, None, &Rect::new(40.0, 40.0, 45.0, 45.0), anyrender::AntiAliasing::Enabled);
            s.pop_layer();
        });
        let kept = cull(&scene, Rect::new(5.0, 5.0, 25.0, 25.0));
        // The window's white, the second layer's push, its first fill, its pop.
        assert_eq!(kept.commands.len(), 4, "{:?}", kept.commands);
        let pushes = kept.commands.iter().filter(|c| matches!(c, RenderCommand::PushClipLayer(_))).count();
        let pops = kept.commands.iter().filter(|c| matches!(c, RenderCommand::PopLayer)).count();
        assert_eq!(pushes, pops);
    }
}

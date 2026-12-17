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
            c.transform
                .transform_rect_bbox(c.shape.bounding_box().inflate(reach, reach))
        }
        RenderCommand::GlyphRun(c) => {
            let size = c.font_size as f64;
            let mut area: Option<Rect> = None;
            for g in &c.glyphs {
                let (x, y) = (g.x as f64, g.y as f64);
                // A glyph's ink from its origin: ascent above, descent below,
                // and its advance (and a little overhang) to the right.
                let ink = Rect::new(
                    x - size * 0.5,
                    y - size * 1.3,
                    x + size * 1.5,
                    y + size * 0.6,
                );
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
            c.transform
                .transform_rect_bbox(c.box_shape.rect.inflate(reach, reach) + c.offset)
        }
    };
    // Antialiasing reaches one pixel past a shape's edge.
    Some(rect.inflate(2.0, 2.0))
}

fn kind(command: &RenderCommand) -> &'static str {
    match command {
        RenderCommand::PushLayer(c) if c.filter.is_some() || c.backdrop_filter.is_some() => {
            "filter layer"
        }
        RenderCommand::PushLayer(_) => "layer",
        RenderCommand::PushClipLayer(_) => "clip layer",
        RenderCommand::PushMaskLayer(_) => "mask layer",
        RenderCommand::PopLayer => "pop",
        RenderCommand::Fill(_) => "fill",
        RenderCommand::Stroke(_) => "stroke",
        RenderCommand::GlyphRun(_) => "text",
        RenderCommand::BoxShadow(_) => "shadow",
    }
}

fn has_filter(command: &RenderCommand) -> bool {
    matches!(command, RenderCommand::PushLayer(c) if c.filter.is_some() || c.backdrop_filter.is_some())
}

/// The commands of `scene` that can touch `area`: what is drawn wholly
/// outside it is left out, and so is a layer (push, contents, pop) whose clip
/// is. Rasterizing a small part then costs what is in it, not the whole
/// page's paths and glyphs.
fn cull(scene: &Scene, area: Rect) -> Scene {
    let mut out = Scene {
        tolerance: scene.tolerance,
        commands: Vec::new(),
    };
    // Depth inside a layer being left out; 0 when none is.
    let mut skipping = 0usize;
    for command in &scene.commands {
        let is_push = matches!(
            command,
            RenderCommand::PushLayer(_)
                | RenderCommand::PushClipLayer(_)
                | RenderCommand::PushMaskLayer(_)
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
            let b = if has_filter(command) {
                b.inflate(FILTER_REACH, FILTER_REACH)
            } else {
                b
            };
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

/// Past this many differences, commands are no longer paired one by one (the
/// pairing costs their product): all between the first and the last
/// difference counts as changed.
const MAX_EDITS: usize = 400;

/// What changed from `old` to `new`, as one rectangle of the window: `None`
/// when nothing did.
///
/// The two lists are paired command by command (the longest common
/// subsequence, Myers' diff): a command in one list with no equal in the
/// other changed its pixels, and only those, inside its bounds. A hover at
/// the top of the page and a tooltip added at its end damage two small
/// rectangles' union, not every command drawn in between.
///
/// Layers: what a layer does (clip, opacity, mask) shows only where its
/// contents draw, so a layer whose push or pop has no equal counts all of
/// its contents as changed, in both lists, and its own clip too if it
/// filters or blends other than normally (those reach pixels its contents do
/// not). If paired pushes and pops nest differently in the two lists, the
/// whole window is said to have changed.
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
    while end < a.len() - start
        && end < b.len() - start
        && a[a.len() - 1 - end] == b[b.len() - 1 - end]
    {
        end += 1;
    }
    let window = Rect::new(0.0, 0.0, width, height);
    let (ma, mb) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let area = match pair(ma, mb, MAX_EDITS) {
        Some(pairs) => paired_area(a, b, start, end, &pairs, window),
        None => {
            // Too many differences: everything in between.
            let mut area: Option<Rect> = None;
            for command in ma.iter().chain(mb) {
                if let Some(r) = bounds(command) {
                    area = Some(area.map_or(r, |x| x.union(r)));
                }
            }
            // Only pops changed: their layers' pixels are what the pushes
            // bound, which this cannot pair up; say everything.
            Some(area.unwrap_or(window))
        }
    };
    if crate::render::frame_log() {
        log_large(ma, mb, a.len(), b.len(), width * height);
    }
    let mut area = area?;
    if a.iter().chain(b).any(has_filter) {
        area = area.inflate(FILTER_REACH, FILTER_REACH);
    }
    let area = area.intersect(window);
    if area.is_zero_area() {
        return None;
    }
    // Whole pixels, outward.
    Some(Rect::new(
        area.x0.floor(),
        area.y0.floor(),
        area.x1.ceil(),
        area.y1.ceil(),
    ))
}

/// The pairs `(i, j)` with `a[i] == b[j]` of a longest common subsequence,
/// in order, or `None` past `max` differences (Myers, O((n + m) d)).
fn pair<T: PartialEq>(a: &[T], b: &[T], max: usize) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = max.min(a.len() + b.len()) as isize;
    let offset = max + 1;
    let at = |k: isize| (k + offset) as usize;
    let mut v = vec![0isize; (2 * max + 3) as usize];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    'search: for d in 0..=max {
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) {
                v[at(k + 1)]
            } else {
                v[at(k - 1)] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[at(k)] = x;
            if x >= n && y >= m {
                found = Some(d);
                break 'search;
            }
            k += 2;
        }
    }
    let last = found?;
    let mut pairs = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (0..=last).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let prev_k = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = v[at(prev_k)];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            pairs.push((x as usize, y as usize));
        }
        if d > 0 {
            (x, y) = (prev_x, prev_y);
        }
    }
    pairs.reverse();
    Some(pairs)
}

/// For each push of `commands`, the index of the pop that closes it.
fn layers(commands: &[RenderCommand]) -> Vec<Option<usize>> {
    let mut closes = vec![None; commands.len()];
    let mut open = Vec::new();
    for (i, c) in commands.iter().enumerate() {
        match c {
            RenderCommand::PushLayer(_)
            | RenderCommand::PushClipLayer(_)
            | RenderCommand::PushMaskLayer(_) => open.push(i),
            RenderCommand::PopLayer => {
                if let Some(p) = open.pop() {
                    closes[p] = Some(i);
                }
            }
            _ => {}
        }
    }
    closes
}

/// Whether a layer reaches pixels its contents do not draw.
fn reaches_past_contents(command: &RenderCommand) -> bool {
    match command {
        RenderCommand::PushLayer(c) => {
            c.filter.is_some()
                || c.backdrop_filter.is_some()
                || c.blend != peniko::BlendMode::default()
        }
        _ => false,
    }
}

/// The changed area of two whole lists, given the pairs of their middles
/// (past `start` equal commands, before `end` equal ones).
fn paired_area(
    a: &[RenderCommand],
    b: &[RenderCommand],
    start: usize,
    end: usize,
    pairs: &[(usize, usize)],
    window: Rect,
) -> Option<Rect> {
    let mut to_b: Vec<Option<usize>> = (0..a.len()).map(|i| (i < start).then_some(i)).collect();
    let mut to_a: Vec<Option<usize>> = (0..b.len()).map(|j| (j < start).then_some(j)).collect();
    for &(i, j) in pairs {
        to_b[start + i] = Some(start + j);
        to_a[start + j] = Some(start + i);
    }
    // The equal ends pair up too.
    for k in 0..end {
        let (i, j) = (a.len() - end + k, b.len() - end + k);
        to_b[i] = Some(j);
        to_a[j] = Some(i);
    }
    let (la, lb) = (layers(a), layers(b));
    let mut area: Option<Rect> = None;
    let mut add = |r: Option<Rect>| {
        if let Some(r) = r {
            area = Some(area.map_or(r, |x| x.union(r)));
        }
    };
    for (list, closes, other, other_closes) in [(a, &la, &to_b, &lb), (b, &lb, &to_a, &la)] {
        for (i, c) in list.iter().enumerate() {
            let is_push = matches!(
                c,
                RenderCommand::PushLayer(_)
                    | RenderCommand::PushClipLayer(_)
                    | RenderCommand::PushMaskLayer(_)
            );
            if !is_push {
                if other[i].is_none() && !matches!(c, RenderCommand::PopLayer) {
                    add(bounds(c));
                }
                continue;
            }
            let Some(pop) = closes[i] else {
                return Some(window);
            };
            match (other[i], other[pop]) {
                (Some(p), Some(q)) => {
                    // Paired both ends: the layer must close at the pair of
                    // its pop in the other list too.
                    if other_closes[p] != Some(q) {
                        return Some(window);
                    }
                }
                _ => {
                    for inner in &list[i + 1..pop] {
                        if !matches!(inner, RenderCommand::PopLayer) {
                            add(bounds(inner));
                        }
                    }
                    if reaches_past_contents(c) {
                        add(bounds(c));
                    }
                }
            }
        }
        // A pop with no push: unbalanced lists, trust nothing.
        let pushes = list
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    RenderCommand::PushLayer(_)
                        | RenderCommand::PushClipLayer(_)
                        | RenderCommand::PushMaskLayer(_)
                )
            })
            .count();
        let pops = list
            .iter()
            .filter(|c| matches!(c, RenderCommand::PopLayer))
            .count();
        if pushes != pops {
            return Some(window);
        }
    }
    area
}

/// The frame log: what made a change large.
fn log_large(
    ma: &[RenderCommand],
    mb: &[RenderCommand],
    a_len: usize,
    b_len: usize,
    window_area: f64,
) {
    let big: Vec<String> = ma
        .iter()
        .map(|c| ("old", c))
        .chain(mb.iter().map(|c| ("new", c)))
        .filter_map(|(side, c)| {
            bounds(c)
                .filter(|r| r.area() > window_area * 0.3)
                .map(|r| (side, c, r))
        })
        .take(4)
        .map(|(side, c, r)| {
            format!(
                "{side} {} {:.0}x{:.0} at ({:.0}, {:.0})",
                kind(c),
                r.width(),
                r.height(),
                r.x0,
                r.y0
            )
        })
        .collect();
    if !big.is_empty() {
        eprintln!(
            "rustx-native damage: {} old and {} new commands between the first and last difference (of {a_len} and {b_len}); large among them: {}",
            ma.len(),
            mb.len(),
            big.join("; ")
        );
    }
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
        Self {
            renderer,
            previous: None,
            last: None,
            region: Vec::new(),
        }
    }

    /// The window was resized or its buffer lost: the next frame is whole.
    pub fn forget(&mut self) {
        self.previous = None;
        self.last = None;
    }

    /// Paint `scene` (`width` × `height`). `age` is how many frames old the
    /// target buffer's content is (0: unknown); `whole` receives the full
    /// window when a part will not do.
    pub fn paint(
        &mut self,
        scene: Scene,
        width: u32,
        height: u32,
        age: u8,
        whole: &mut [u8],
    ) -> Painted {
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
                self.renderer
                    .render(|p| inside.replay(p, shift), &mut self.region);
                self.renderer.reset();
                self.previous = Some(scene);
                Painted::Part(r)
            }
            None => {
                self.renderer.resize(width, height);
                self.renderer
                    .render(|p| scene.replay(p, Affine::IDENTITY), whole);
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
            s.fill(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                color,
                None,
                &Rect::new(x, 10.0, x + 10.0, 20.0),
                anyrender::AntiAliasing::Enabled,
            );
            s.fill(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                peniko::Color::BLACK,
                None,
                &Rect::new(60.0, 60.0, 90.0, 90.0),
                anyrender::AntiAliasing::Enabled,
            );
        })
    }

    #[test]
    fn only_what_moved_is_damaged() {
        let red = peniko::Color::from_rgb8(255, 0, 0);
        assert_eq!(
            changed(&square(10.0, red), &square(10.0, red), 100.0, 100.0),
            None,
            "same frame, nothing"
        );
        let moved =
            changed(&square(10.0, red), &square(30.0, red), 100.0, 100.0).expect("a change");
        assert!(
            moved.contains(kurbo::Point::new(15.0, 15.0))
                && moved.contains(kurbo::Point::new(35.0, 15.0)),
            "old and new place: {moved:?}"
        );
        assert!(
            !moved.contains(kurbo::Point::new(75.0, 75.0)),
            "the black square did not change: {moved:?}"
        );
    }

    #[test]
    fn a_partial_frame_has_the_pixels_of_a_whole_one() {
        let red = peniko::Color::from_rgb8(255, 0, 0);
        let mut painter = Painter::new();
        let mut whole = vec![0u8; 100 * 100 * 4];
        assert!(matches!(
            painter.paint(square(10.0, red), 100, 100, 0, &mut whole),
            Painted::Whole(_)
        ));
        let Painted::Part(r) = painter.paint(square(30.0, red), 100, 100, 1, &mut whole) else {
            panic!("a part")
        };
        // Put the part in place, then compare with a whole frame of the same scene.
        let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
        for (row, line) in painter.region.chunks_exact(rw * 4).enumerate() {
            let at = ((y0 + row) * 100 + x0) * 4;
            whole[at..at + rw * 4].copy_from_slice(line);
        }
        let mut fresh = Painter::new();
        let mut expected = vec![0u8; 100 * 100 * 4];
        fresh.paint(square(30.0, red), 100, 100, 0, &mut expected);
        assert!(
            whole == expected,
            "the window after the part equals a whole repaint"
        );
    }

    #[test]
    fn culling_keeps_what_touches_the_area_and_balanced_layers() {
        let scene = record(100, 100, |s| {
            s.push_clip_layer(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                &Rect::new(60.0, 60.0, 90.0, 90.0),
            );
            s.fill(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                peniko::Color::BLACK,
                None,
                &Rect::new(60.0, 60.0, 90.0, 90.0),
                anyrender::AntiAliasing::Enabled,
            );
            s.pop_layer();
            s.push_clip_layer(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                &Rect::new(0.0, 0.0, 50.0, 50.0),
            );
            s.fill(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                peniko::Color::BLACK,
                None,
                &Rect::new(10.0, 10.0, 20.0, 20.0),
                anyrender::AntiAliasing::Enabled,
            );
            s.fill(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                peniko::Color::BLACK,
                None,
                &Rect::new(40.0, 40.0, 45.0, 45.0),
                anyrender::AntiAliasing::Enabled,
            );
            s.pop_layer();
        });
        let kept = cull(&scene, Rect::new(5.0, 5.0, 25.0, 25.0));
        // The window's white, the second layer's push, its first fill, its pop.
        assert_eq!(kept.commands.len(), 4, "{:?}", kept.commands);
        let pushes = kept
            .commands
            .iter()
            .filter(|c| matches!(c, RenderCommand::PushClipLayer(_)))
            .count();
        let pops = kept
            .commands
            .iter()
            .filter(|c| matches!(c, RenderCommand::PopLayer))
            .count();
        assert_eq!(pushes, pops);
    }

    fn fill(s: &mut Scene, r: Rect, c: peniko::Color) {
        s.fill(
            peniko::Fill::NonZero,
            Affine::IDENTITY,
            c,
            None,
            &r,
            anyrender::AntiAliasing::Enabled,
        );
    }

    /// A page: a hover at its top, a big unchanged background, a popover at
    /// its end in a layer with opacity.
    fn page(hovered: bool, popover: bool) -> Scene {
        record(400, 300, |s| {
            fill(
                s,
                Rect::new(10.0, 10.0, 60.0, 30.0),
                if hovered {
                    peniko::Color::from_rgb8(200, 200, 255)
                } else {
                    peniko::Color::WHITE
                },
            );
            for i in 0..20 {
                fill(
                    s,
                    Rect::new(0.0, 40.0, 400.0, 300.0),
                    peniko::Color::from_rgb8(240, 240, 240),
                );
                fill(
                    s,
                    Rect::new(100.0 + i as f64 * 5.0, 100.0, 110.0 + i as f64 * 5.0, 110.0),
                    peniko::Color::BLACK,
                );
            }
            if popover {
                s.push_layer(
                    peniko::Fill::NonZero,
                    peniko::BlendMode::default(),
                    0.8,
                    Affine::IDENTITY,
                    &Rect::new(0.0, 0.0, 400.0, 300.0),
                    None,
                    None,
                );
                fill(s, Rect::new(70.0, 10.0, 150.0, 30.0), peniko::Color::BLACK);
                s.pop_layer();
            }
        })
    }

    #[test]
    fn a_hover_and_a_popover_damage_their_own_places_only() {
        let area = changed(&page(false, false), &page(true, true), 400.0, 300.0).expect("a change");
        assert!(
            area.contains(kurbo::Point::new(20.0, 20.0)),
            "the hover: {area:?}"
        );
        assert!(
            area.contains(kurbo::Point::new(100.0, 20.0)),
            "the popover: {area:?}"
        );
        assert!(
            area.y1 < 40.0,
            "the background between them did not change: {area:?}"
        );
        let closed =
            changed(&page(true, true), &page(true, false), 400.0, 300.0).expect("a change");
        assert!(
            closed.y1 < 40.0 && closed.x0 > 60.0,
            "the popover alone: {closed:?}"
        );
    }

    /// Random scenes of fills and nested layers (opacity, clips), changed at
    /// random: wherever the area says nothing changed, a whole repaint of the
    /// new scene has the pixels the old one had.
    #[test]
    fn what_the_area_leaves_out_did_not_change() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        #[derive(Clone)]
        enum Op {
            Fill(Rect, u8),
            Layer(f32, Rect),
            Clip(Rect),
            Pop,
        }
        let rect = |next: &mut dyn FnMut(u64) -> u64| {
            let (x, y) = (next(56) as f64, next(56) as f64);
            Rect::new(x, y, x + 4.0 + next(40) as f64, y + 4.0 + next(40) as f64)
        };
        let build = |ops: &[Op]| {
            record(64, 64, |s| {
                let mut depth = 0;
                for op in ops {
                    match op {
                        Op::Fill(r, g) => fill(s, *r, peniko::Color::from_rgb8(*g, 255 - *g, 128)),
                        Op::Layer(alpha, r) => {
                            s.push_layer(
                                peniko::Fill::NonZero,
                                peniko::BlendMode::default(),
                                *alpha,
                                Affine::IDENTITY,
                                r,
                                None,
                                None,
                            );
                            depth += 1;
                        }
                        Op::Clip(r) => {
                            s.push_clip_layer(peniko::Fill::NonZero, Affine::IDENTITY, r);
                            depth += 1;
                        }
                        Op::Pop if depth > 0 => {
                            s.pop_layer();
                            depth -= 1;
                        }
                        Op::Pop => {}
                    }
                }
                for _ in 0..depth {
                    s.pop_layer();
                }
            })
        };
        let pixels = |scene: Scene| {
            let mut out = vec![0u8; 64 * 64 * 4];
            Painter::new().paint(scene, 64, 64, 0, &mut out);
            out
        };
        for round in 0..300 {
            let mut ops: Vec<Op> = (0..12)
                .map(|_| match next(5) {
                    0 => Op::Layer(0.5, rect(&mut next)),
                    1 => Op::Clip(rect(&mut next)),
                    2 => Op::Pop,
                    _ => Op::Fill(rect(&mut next), next(255) as u8),
                })
                .collect();
            let old = ops.clone();
            for _ in 0..1 + next(3) {
                let at = next(ops.len() as u64 + 1) as usize;
                match next(4) {
                    0 if !ops.is_empty() => {
                        ops.remove(at.min(ops.len() - 1));
                    }
                    1 => ops.insert(at, Op::Pop),
                    2 => ops.insert(at, Op::Layer(0.5, rect(&mut next))),
                    _ => ops.insert(at, Op::Fill(rect(&mut next), next(255) as u8)),
                }
            }
            let (a, b) = (build(&old), build(&ops));
            let area = changed(&a, &b, 64.0, 64.0);
            let (pa, pb) = (pixels(build(&old)), pixels(build(&ops)));
            for y in 0..64 {
                for x in 0..64 {
                    let inside = area.is_some_and(|r| {
                        r.contains(kurbo::Point::new(x as f64 + 0.5, y as f64 + 0.5))
                    });
                    let at = (y * 64 + x) * 4;
                    assert!(
                        inside || pa[at..at + 4] == pb[at..at + 4],
                        "round {round}: pixel ({x}, {y}) changed outside {area:?}"
                    );
                }
            }
        }
    }
}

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
    Scene {
        tolerance: scene.tolerance,
        commands: cull_commands(&scene.commands, area),
    }
}

fn cull_commands(commands: &[RenderCommand], area: Rect) -> Vec<RenderCommand> {
    let mut out = Vec::new();
    // Depth inside a layer being left out; 0 when none is.
    let mut skipping = 0usize;
    for command in commands {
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
        out.push(command.clone());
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
/// not). A command whose layers, out to the window, are not all paired
/// counts as changed. Only lists whose pushes and pops do not balance say
/// the whole window changed.
#[cfg(any(test, feature = "gpu"))]
pub(crate) fn changed(old: &Scene, new: &Scene, width: f64, height: f64) -> Option<Rect> {
    changed_parts(old, new, width, height)?
        .into_iter()
        .reduce(|x, y| x.union(y))
}

/// Most parts a frame paints apart: each costs a cull and a raster call.
const MAX_PARTS: usize = 6;

/// What [`changed`] says, as up to [`MAX_PARTS`] rectangles: a change in the
/// sidebar and one in the middle of the window are painted apart, not as the
/// one rectangle that spans both (which was past [`FULL_SHARE`]).
pub(crate) fn changed_parts(
    old: &Scene,
    new: &Scene,
    width: f64,
    height: f64,
) -> Option<Vec<Rect>> {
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
    // Past `MAX_EDITS` differences, commands drawn once on each side anchor
    // the pairing and the diff runs between them: without pairs, a view
    // switch re-nested the app's own layer and was a whole repaint.
    let pairs = anchored_pairs(ma, mb, 0);
    let area = paired_area(a, b, start, end, &pairs, window);
    if crate::render::frame_log() {
        log_large(ma, mb, a.len(), b.len(), width * height);
    }
    let reach = if a.iter().chain(b).any(has_filter) {
        FILTER_REACH
    } else {
        0.0
    };
    let mut parts: Vec<Rect> = area?
        .into_iter()
        .map(|r| r.inflate(reach, reach).intersect(window))
        .filter(|r| !r.is_zero_area())
        // Whole pixels, outward.
        .map(|r| Rect::new(r.x0.floor(), r.y0.floor(), r.x1.ceil(), r.y1.ceil()))
        .collect();
    coalesce(&mut parts, MAX_PARTS);
    (!parts.is_empty()).then_some(parts)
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

/// Pairs of equal commands of `a` and `b`, in order: Myers' when it takes no
/// more than [`MAX_EDITS`], else anchored on the commands that appear once
/// in each list (patience diff) with Myers between the anchors. A segment
/// with neither pairs nothing, which only says more changed.
fn anchored_pairs(a: &[RenderCommand], b: &[RenderCommand], depth: usize) -> Vec<(usize, usize)> {
    if let Some(pairs) = pair(a, b, MAX_EDITS) {
        return pairs;
    }
    if depth > 8 {
        return Vec::new();
    }
    use std::collections::HashMap;
    use std::hash::{Hash, Hasher};
    let key = |c: &RenderCommand| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        kind(c).hash(&mut h);
        if let Some(r) = bounds(c) {
            for v in [r.x0, r.y0, r.x1, r.y1] {
                v.to_bits().hash(&mut h);
            }
        }
        h.finish()
    };
    // key -> (count in a, index in a, count in b, index in b)
    let mut seen: HashMap<u64, (u32, usize, u32, usize)> = HashMap::new();
    for (i, c) in a.iter().enumerate() {
        let e = seen.entry(key(c)).or_insert((0, i, 0, 0));
        e.0 += 1;
    }
    for (j, c) in b.iter().enumerate() {
        if let Some(e) = seen.get_mut(&key(c)) {
            e.2 += 1;
            e.3 = j;
        }
    }
    let mut unique: Vec<(usize, usize)> = seen
        .values()
        .filter(|e| e.0 == 1 && e.2 == 1 && a[e.1] == b[e.3])
        .map(|e| (e.1, e.3))
        .collect();
    unique.sort_unstable();
    // The longest run increasing in both lists (patience sorting).
    let mut tails: Vec<usize> = Vec::new();
    let mut back: Vec<Option<usize>> = vec![None; unique.len()];
    for (n, &(_, j)) in unique.iter().enumerate() {
        let at = tails.partition_point(|&t| unique[t].1 < j);
        back[n] = at.checked_sub(1).map(|p| tails[p]);
        if at == tails.len() {
            tails.push(n);
        } else {
            tails[at] = n;
        }
    }
    let mut anchors = Vec::new();
    let mut at = tails.last().copied();
    while let Some(n) = at {
        anchors.push(unique[n]);
        at = back[n];
    }
    anchors.reverse();
    if anchors.is_empty() {
        return Vec::new();
    }
    let mut pairs = Vec::new();
    let (mut i0, mut j0) = (0, 0);
    for &(i, j) in anchors.iter().chain(std::iter::once(&(a.len(), b.len()))) {
        for (x, y) in anchored_pairs(&a[i0..i], &b[j0..j], depth + 1) {
            pairs.push((i0 + x, j0 + y));
        }
        if i < a.len() {
            pairs.push((i, j));
        }
        (i0, j0) = (i + 1, j + 1);
    }
    pairs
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
) -> Option<Vec<Rect>> {
    let mut rects = Vec::new();
    if !paired_rects(a, b, start, end, pairs, &mut rects) {
        return Some(vec![window]);
    }
    (!rects.is_empty()).then_some(rects)
}

/// The rectangles [`paired_area`] unites, into `out`; `false` when a list's
/// pushes and pops do not balance (then the whole window changed).
///
/// A command draws the same pixels in both lists when it is paired and so
/// are the layers around it, one by one, out to the window: same clip, same
/// group to composite with. Anything else adds its bounds, and so does the
/// clip of a changed layer that reaches past its contents. A layer that
/// closes elsewhere in the other list (a portal drawn after the app's own
/// layer) changes only what moved in or out of it, not all it holds.
fn paired_rects(
    a: &[RenderCommand],
    b: &[RenderCommand],
    start: usize,
    end: usize,
    pairs: &[(usize, usize)],
    out: &mut Vec<Rect>,
) -> bool {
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
    let (Some(pa), Some(pb)) = (parents(a), parents(b)) else {
        return false;
    };
    for (list, parent, other, other_parent) in [(a, &pa, &to_b, &pb), (b, &pb, &to_a, &pa)] {
        // `same[p]`: the layer pushed at `p` and those around it are paired.
        let mut same: Vec<Option<bool>> = vec![None; list.len()];
        let mut layered = |mut at: Option<usize>, mut there: Option<usize>| -> bool {
            let mut seen = Vec::new();
            let answer = loop {
                match (at, there) {
                    (None, None) => break true,
                    (Some(p), Some(q)) => {
                        // The memo is for `p` with its own pair: check that first.
                        if other[p] != Some(q) {
                            break false;
                        }
                        if let Some(known) = same[p] {
                            break known;
                        }
                        seen.push(p);
                        (at, there) = (parent[p], other_parent[q]);
                    }
                    _ => break false,
                }
            };
            for p in seen {
                same[p] = Some(answer);
            }
            answer
        };
        for (i, c) in list.iter().enumerate() {
            if matches!(c, RenderCommand::PopLayer) {
                continue;
            }
            let kept = other[i].is_some_and(|j| layered(parent[i], other_parent[j]));
            if kept {
                continue;
            }
            if !is_push(c) || reaches_past_contents(c) {
                out.extend(bounds(c));
            }
        }
    }
    true
}

/// For each command, the push of the innermost layer it is drawn in; `None`
/// when the pushes and pops do not balance.
fn parents(commands: &[RenderCommand]) -> Option<Vec<Option<usize>>> {
    let mut parent = vec![None; commands.len()];
    let mut open: Vec<usize> = Vec::new();
    for (i, c) in commands.iter().enumerate() {
        parent[i] = open.last().copied();
        if is_push(c) {
            open.push(i);
        } else if matches!(c, RenderCommand::PopLayer) {
            open.pop()?;
        }
    }
    open.is_empty().then_some(parent)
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

fn is_push(command: &RenderCommand) -> bool {
    matches!(
        command,
        RenderCommand::PushLayer(_)
            | RenderCommand::PushClipLayer(_)
            | RenderCommand::PushMaskLayer(_)
    )
}

/// A layer that only clips: no opacity, blend, filter or mask.
fn plain_clip(command: &RenderCommand) -> bool {
    match command {
        RenderCommand::PushClipLayer(_) => true,
        RenderCommand::PushLayer(l) => {
            l.alpha == 1.0
                && l.blend == peniko::BlendMode::default()
                && l.filter.is_none()
                && l.backdrop_filter.is_none()
        }
        _ => false,
    }
}

fn transform_of(command: &RenderCommand) -> Option<Affine> {
    Some(match command {
        RenderCommand::PushLayer(c) => c.transform,
        RenderCommand::PushClipLayer(c) => c.transform,
        RenderCommand::PushMaskLayer(c) => c.transform,
        RenderCommand::PopLayer => return None,
        RenderCommand::Fill(c) => c.transform,
        RenderCommand::Stroke(c) => c.transform,
        RenderCommand::GlyphRun(c) => c.transform,
        RenderCommand::BoxShadow(c) => c.transform,
    })
}

/// `command` drawn `by` pixels further.
fn moved(command: &RenderCommand, by: kurbo::Vec2) -> RenderCommand {
    let mut c = command.clone();
    match &mut c {
        RenderCommand::PushLayer(c) => c.transform = c.transform.then_translate(by),
        RenderCommand::PushClipLayer(c) => c.transform = c.transform.then_translate(by),
        RenderCommand::PushMaskLayer(c) => c.transform = c.transform.then_translate(by),
        RenderCommand::PopLayer => {}
        RenderCommand::Fill(c) => c.transform = c.transform.then_translate(by),
        RenderCommand::Stroke(c) => c.transform = c.transform.then_translate(by),
        RenderCommand::GlyphRun(c) => c.transform = c.transform.then_translate(by),
        RenderCommand::BoxShadow(c) => c.transform = c.transform.then_translate(by),
    }
    c
}

fn whole_pixels(v: f64) -> Option<i32> {
    ((v - v.round()).abs() < 1e-3).then_some(v.round() as i32)
}

/// The window's rectangle a plain clip layer cuts to, when it is one
/// rectangle on whole pixels (a rounded or rotated clip is not).
fn clip_rect(command: &RenderCommand) -> Option<Rect> {
    if !plain_clip(command) {
        return None;
    }
    let (clip, transform) = match command {
        RenderCommand::PushLayer(c) => (&c.clip, c.transform),
        RenderCommand::PushClipLayer(c) => (&c.clip, c.transform),
        _ => return None,
    };
    let [_, b, c, _, _, _] = transform.as_coeffs();
    if b != 0.0 || c != 0.0 {
        return None;
    }
    let local = clip.bounding_box();
    if (clip.area().abs() - local.area()).abs() > 0.01 {
        return None;
    }
    let r = transform.transform_rect_bbox(local);
    let (x0, y0) = (whole_pixels(r.x0)?, whole_pixels(r.y0)?);
    let (x1, y1) = (whole_pixels(r.x1)?, whole_pixels(r.y1)?);
    (x1 > x0 && y1 > y0).then(|| Rect::new(x0 as f64, y0 as f64, x1 as f64, y1 as f64))
}

/// A frame that is the last one with a scroller's contents moved: what
/// [`Painter`] copies instead of painting, and what it still paints.
#[derive(Debug)]
pub(crate) struct Scroll {
    /// The scroller's box on the window, whose pixels move by `(dx, dy)`.
    pub clip: Rect,
    pub dx: i32,
    pub dy: i32,
    /// Painted after the copy: the strip scrolled into view, and what
    /// moved otherwise (a sticky header, what is drawn over the box).
    pub repaint: Vec<Rect>,
    /// Where the scroller's clip layer is pushed, in both lists: what is
    /// drawn before it is the backdrop the copy assumes uniform.
    pub push: usize,
}

/// Whether `new` is `old` with one scroller's contents moved by whole
/// pixels. The copy is exact for the commands that moved: the same
/// commands moved by whole pixels rasterize to the same pixels moved.
/// Everything else in the box (what did not move with the scroll, what is
/// drawn over it) is painted again; the backdrop behind the box is checked
/// by [`Painter`] (it must be one colour, or the copy would move it too).
pub(crate) fn scrolled(old: &Scene, new: &Scene, width: f64, height: f64) -> Option<Scroll> {
    let (a, b) = (&old.commands, &new.commands);
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if start == a.len() && start == b.len() {
        return None;
    }
    // The layers open where the lists part: the innermost is the scroller.
    let mut open = Vec::new();
    for (i, c) in a[..start].iter().enumerate() {
        if is_push(c) {
            open.push(i);
        } else if matches!(c, RenderCommand::PopLayer) {
            open.pop();
        }
    }
    if !open.iter().all(|&i| plain_clip(&a[i])) {
        return None;
    }
    let push = *open.last()?;
    let clip = clip_rect(&a[push])?;
    let (pop_a, pop_b) = (layers(a)[push]?, layers(b)[push]?);
    let (inside_a, inside_b) = (&a[push + 1..pop_a], &b[push + 1..pop_b]);
    if inside_a
        .iter()
        .chain(inside_b)
        .any(|c| matches!(c, RenderCommand::PushLayer(l) if l.backdrop_filter.is_some()))
    {
        return None;
    }
    // How far the contents moved: the move most commands are the old ones
    // moved by. Commands are compared at a few offsets, since rows scrolled
    // out of the box are not drawn and the lists slide (a scrollbar's thumb
    // moves too, less).
    let mut votes: Vec<((i32, i32), usize)> = Vec::new();
    for k in -6isize..=6 {
        // A few dozen commands past the first that differs are enough.
        let from = inside_a
            .iter()
            .zip(inside_b)
            .take_while(|(x, y)| x == y)
            .count();
        for (i, x) in inside_a.iter().enumerate().skip(from).take(32) {
            let Some(y) = inside_b.get(i.wrapping_add_signed(k)) else {
                continue;
            };
            let (Some(tx), Some(ty)) = (transform_of(x), transform_of(y)) else {
                continue;
            };
            let (tx, ty) = (tx.as_coeffs(), ty.as_coeffs());
            if x == y || tx[..4] != ty[..4] || kind(x) != kind(y) {
                continue;
            }
            let (Some(dx), Some(dy)) = (whole_pixels(ty[4] - tx[4]), whole_pixels(ty[5] - tx[5]))
            else {
                continue;
            };
            // Only a command that is the other one moved votes (rows that
            // look alike would vote for moves by whole rows otherwise).
            if (dx == 0 && dy == 0) || moved(x, kurbo::Vec2::new(dx as f64, dy as f64)) != *y {
                continue;
            }
            match votes.iter_mut().find(|(d, _)| *d == (dx, dy)) {
                Some((_, n)) => *n += 1,
                None => votes.push(((dx, dy), 1)),
            }
        }
    }
    let ((dx, dy), _) = votes.into_iter().max_by_key(|(_, n)| *n)?;
    let by = kurbo::Vec2::new(dx as f64, dy as f64);
    let shifted: Vec<RenderCommand> = inside_a.iter().map(|c| moved(c, by)).collect();
    let pairs = pair(&shifted, inside_b, MAX_EDITS)?;
    let window = Rect::new(0.0, 0.0, width, height);
    let mut repaint = Vec::new();
    // Inside the box: the old contents moved against the new ones.
    let mut inside = Vec::new();
    if !paired_rects(&shifted, inside_b, 0, 0, &pairs, &mut inside) {
        return None;
    }
    repaint.extend(inside.into_iter().map(|r| r.intersect(clip)));
    // The strips the copy has no source for.
    if dy > 0 {
        repaint.push(Rect::new(clip.x0, clip.y0, clip.x1, clip.y0 + dy as f64));
    } else if dy < 0 {
        repaint.push(Rect::new(clip.x0, clip.y1 + dy as f64, clip.x1, clip.y1));
    }
    if dx > 0 {
        repaint.push(Rect::new(clip.x0, clip.y0, clip.x0 + dx as f64, clip.y1));
    } else if dx < 0 {
        repaint.push(Rect::new(clip.x1 + dx as f64, clip.y0, clip.x1, clip.y1));
    }
    // After the box: drawn over it (copied along, must be put back) or
    // changed (a scrollbar's thumb).
    let (after_a, after_b) = (&a[pop_a + 1..], &b[pop_b + 1..]);
    for c in after_a.iter().chain(after_b) {
        let reach = if has_filter(c) { FILTER_REACH } else { 0.0 };
        if let Some(r) = bounds(c).map(|r| r.inflate(reach, reach))
            && !r.intersect(clip).is_zero_area()
        {
            repaint.push(r.intersect(clip));
            repaint.push((r + by).intersect(clip));
        }
    }
    let pairs = pair(after_a, after_b, MAX_EDITS)?;
    let mut paired_a = vec![false; after_a.len()];
    let mut paired_b = vec![false; after_b.len()];
    for &(i, j) in &pairs {
        (paired_a[i], paired_b[j]) = (true, true);
    }
    for (c, paired) in after_a
        .iter()
        .zip(paired_a)
        .chain(after_b.iter().zip(paired_b))
    {
        if paired {
            continue;
        }
        if is_push(c) || matches!(c, RenderCommand::PopLayer) || has_filter(c) {
            return None;
        }
        repaint.extend(bounds(c));
    }
    // Whole pixels, outward, on the window; nothing empty.
    let mut repaint: Vec<Rect> = repaint
        .into_iter()
        .map(|r| Rect::new(r.x0.floor(), r.y0.floor(), r.x1.ceil(), r.y1.ceil()).intersect(window))
        .filter(|r| !r.is_zero_area())
        .collect();
    coalesce(&mut repaint, 8);
    // Worth it only while most of the box is copied.
    let painted: f64 = repaint.iter().map(|r| r.area()).sum();
    (painted < clip.area() * FULL_SHARE).then_some(Scroll {
        clip,
        dx,
        dy,
        repaint,
        push,
    })
}

/// Merge `rects` until at most `max` remain, and while two overlap or touch
/// with nothing between them: each time the pair whose union adds the
/// least area nobody asked for.
/// Pixels two parts may add by painting as one (a 128 × 128 square).
const MERGE_WASTE: f64 = 16384.0;

fn coalesce(rects: &mut Vec<Rect>, max: usize) {
    let waste = |a: Rect, b: Rect| a.union(b).area() - a.area() - b.area() + a.intersect(b).area();
    // Small waste is cheaper than one more raster call and cull; but not more
    // than the two themselves, or far apart specks joined into a band.
    let cheap = |a: Rect, b: Rect| waste(a, b) <= MERGE_WASTE.min((a.area() + b.area()) / 2.0);
    if rects.len() > 32 {
        // Too many to pair up: each joins the group it wastes least on, a new
        // one while there are fewer than 32 (one rectangle for all of them
        // spanned the window: a change in the middle and one in the sidebar
        // were a whole repaint).
        let mut groups: Vec<Rect> = Vec::new();
        for &r in rects.iter() {
            let best = groups
                .iter()
                .enumerate()
                .map(|(i, &g)| (waste(g, r), i))
                .min_by(|x, y| x.0.total_cmp(&y.0));
            match best {
                Some((_, i)) if cheap(groups[i], r) || groups.len() >= 32 => {
                    groups[i] = groups[i].union(r)
                }
                _ => groups.push(r),
            }
        }
        *rects = groups;
    }
    loop {
        let mut best: Option<(f64, usize, usize)> = None;
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let waste = waste(rects[i], rects[j]);
                if best.is_none_or(|(w, _, _)| waste < w) {
                    best = Some((waste, i, j));
                }
            }
        }
        match best {
            Some((_, i, j)) if cheap(rects[i], rects[j]) || rects.len() > max => {
                let b = rects.swap_remove(j);
                rects[i] = rects[i].union(b);
            }
            _ => return,
        }
    }
}

/// Move the pixels of `clip` (whole pixels, inside a `width`-wide buffer of
/// 4-byte pixels) by `(dx, dy)`; what has no source inside the box stays.
fn shift(buffer: &mut [u8], width: usize, clip: Rect, dx: i32, dy: i32) {
    let (x0, y0, x1, y1) = (
        clip.x0 as i32,
        clip.y0 as i32,
        clip.x1 as i32,
        clip.y1 as i32,
    );
    let (from_x, to_x) = (x0.max(x0 + dx), x1.min(x1 + dx));
    let (from_y, to_y) = (y0.max(y0 + dy), y1.min(y1 + dy));
    if from_x >= to_x || from_y >= to_y {
        return;
    }
    let row = (to_x - from_x) as usize * 4;
    let mut copy = |y: i32| {
        let src = ((y - dy) as usize * width + (from_x - dx) as usize) * 4;
        let dst = (y as usize * width + from_x as usize) * 4;
        buffer.copy_within(src..src + row, dst);
    };
    // Rows move down: start from the bottom, so no source is overwritten first.
    if dy > 0 {
        (from_y..to_y).rev().for_each(&mut copy);
    } else {
        (from_y..to_y).for_each(&mut copy);
    }
}

/// The pixels of a frame, painted where they changed.
pub(crate) struct Painter {
    renderer: VelloCpuImageRenderer,
    previous: Option<Scene>,
    /// The region painted for the last frame, for buffers two frames old.
    last: Option<Rect>,
    /// The region's pixels, RGBA (a scroll's parts, one after the other).
    pub region: Vec<u8>,
    /// The last backdrop checked behind a scroller: its box, the commands
    /// drawn there, and whether they paint it one colour.
    backdrop: Option<(Rect, Vec<RenderCommand>, bool)>,
    /// Scrolls move pixels instead of painting them (`RUSTX_SCROLL_COPY=0`
    /// turns it off).
    pub copy_scrolls: bool,
}

/// What [`Painter::paint`] did.
pub(crate) enum Painted {
    /// The same frame as the last: nothing to show.
    Nothing,
    /// These parts of the window: `region` holds their pixels, one part
    /// after the other, row by row.
    Part(Vec<Rect>),
    /// The whole window, into the buffer given; with what changed, when
    /// it was too much for a part (for the frame log).
    Whole(Option<Rect>),
    /// A scroller's box moved in the buffer given, then these parts
    /// painted: `region` holds their pixels, one part after the other.
    Scrolled { clip: Rect, parts: Vec<Rect> },
}

impl Painted {
    /// The share of a `width` × `height` window that changed on screen.
    pub fn share(&self, width: u32, height: u32) -> f64 {
        let window = width as f64 * height as f64;
        match self {
            Painted::Nothing => 0.0,
            Painted::Whole(_) => 1.0,
            Painted::Part(parts) => parts.iter().map(Rect::area).sum::<f64>() / window,
            Painted::Scrolled { clip, .. } => clip.area() / window,
        }
    }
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
            backdrop: None,
            copy_scrolls: std::env::var("RUSTX_SCROLL_COPY").map_or(true, |v| v != "0"),
        }
    }

    /// The painted parts and their pixels, RGBA, row by row.
    pub fn parts<'a>(&'a self, painted: &'a Painted) -> Vec<(Rect, &'a [u8])> {
        let rects: &[Rect] = match painted {
            Painted::Part(parts) => parts,
            Painted::Scrolled { parts, .. } => parts,
            _ => &[],
        };
        let mut at = 0;
        rects
            .iter()
            .map(|r| {
                let len = (r.width() * r.height()) as usize * 4;
                at += len;
                (*r, &self.region[at - len..at])
            })
            .collect()
    }

    /// Paint `scene` inside `r` and add its pixels to `region`.
    fn raster(&mut self, scene: &Scene, r: Rect) {
        let (rw, rh) = (r.width() as u32, r.height() as u32);
        let at = self.region.len();
        self.region.resize(at + (rw * rh * 4) as usize, 0);
        self.renderer.resize(rw, rh);
        let shift = Affine::translate((-r.x0, -r.y0));
        let inside = cull(scene, r);
        self.renderer
            .render(|p| inside.replay(p, shift), &mut self.region[at..]);
        self.renderer.reset();
    }

    /// Whether what `scene` draws before the scroller's layer paints its box
    /// one colour: then moving the box's pixels moves only its contents.
    fn plain_backdrop(&mut self, scene: &Scene, scroll: &Scroll) -> bool {
        let mut behind = cull_commands(&scene.commands[..scroll.push], scroll.clip);
        if let Some((clip, commands, plain)) = &self.backdrop
            && *clip == scroll.clip
            && *commands == behind
        {
            return *plain;
        }
        let key = behind.clone();
        // Close the layers the scroller is in.
        let open = behind.iter().filter(|c| is_push(c)).count()
            - behind
                .iter()
                .filter(|c| matches!(c, RenderCommand::PopLayer))
                .count();
        behind.extend(std::iter::repeat_n(RenderCommand::PopLayer, open));
        let behind = Scene {
            tolerance: scene.tolerance,
            commands: behind,
        };
        let saved = std::mem::take(&mut self.region);
        self.raster(&behind, scroll.clip);
        let pixels = std::mem::replace(&mut self.region, saved);
        let plain = pixels.as_chunks::<4>().0.windows(2).all(|w| w[0] == w[1]);
        self.backdrop = Some((scroll.clip, key, plain));
        plain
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
        // A scroll onto last frame's buffer: move its pixels, paint the rest.
        let scroll = match (&self.previous, age) {
            (Some(previous), 1) if self.copy_scrolls => scrolled(previous, &scene, w, h),
            _ => None,
        };
        if let Some(scroll) = scroll
            && self.plain_backdrop(&scene, &scroll)
        {
            shift(whole, width as usize, scroll.clip, scroll.dx, scroll.dy);
            self.region.clear();
            for &r in &scroll.repaint {
                self.raster(&scene, r);
            }
            self.last = Some(scroll.repaint.iter().fold(scroll.clip, |a, r| a.union(*r)));
            self.previous = Some(scene);
            return Painted::Scrolled {
                clip: scroll.clip,
                parts: scroll.repaint,
            };
        }
        let parts = match &self.previous {
            Some(previous) => changed_parts(previous, &scene, w, h),
            None => Some(vec![window]),
        };
        let changed = parts
            .as_ref()
            .and_then(|p| p.iter().copied().reduce(|x, y| x.union(y)));
        // A buffer two frames old also lacks what changed the frame before.
        let area = match (age, parts, self.last) {
            (_, None, _) if age == 1 => {
                self.previous = Some(scene);
                return Painted::Nothing;
            }
            (1, Some(p), _) => Some(p),
            (2, Some(mut p), Some(last)) => {
                p.push(last);
                coalesce(&mut p, MAX_PARTS);
                Some(p)
            }
            (2, None, Some(last)) => Some(vec![last]),
            _ => None,
        };
        self.last = changed;
        let part =
            area.filter(|p| p.iter().map(Rect::area).sum::<f64>() < window.area() * FULL_SHARE);
        match part {
            Some(parts) => {
                self.region.clear();
                for &r in &parts {
                    self.raster(&scene, r);
                }
                self.previous = Some(scene);
                Painted::Part(parts)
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

/// Whether the window is see-through (`Config::transparent`): no white
/// is laid under the page.
pub(crate) static SEE_THROUGH: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// What the engine paints of a see-through window itself
/// (`Config::tint`, `Config::corner_radius`): a colour under the page, and
/// rounded corners that clip all of it. Not CSS: the root's background is
/// propagated to the whole canvas, so a `border-radius` on it rounds
/// nothing, and an application should not have to write a stylesheet to
/// get the window it asked `Config` for.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Surface {
    pub tint: Option<(u8, u8, u8, u8)>,
    /// Logical pixels.
    pub radius: f64,
    /// `Config::glass`: a sheen under the page, a rim over it.
    pub glass: bool,
}

static SURFACE: std::sync::Mutex<Surface> = std::sync::Mutex::new(Surface {
    tint: None,
    radius: 0.0,
    glass: false,
});
/// The window's scale factor, as `f64` bits (1.0 until the host says).
static SCALE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0x3FF0_0000_0000_0000);

/// Say what the window is (`Config::transparent` and its surface).
pub(crate) fn see_through(transparent: bool, surface: Surface) {
    SEE_THROUGH.store(transparent, std::sync::atomic::Ordering::Relaxed);
    *SURFACE.lock().unwrap_or_else(|p| p.into_inner()) = surface;
}

/// The window's scale factor, for the corners' radius in pixels.
pub(crate) fn set_scale(scale: f64) {
    SCALE.store(scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// A recording to paint into: the window's white, then the page.
pub(crate) fn record(width: u32, height: u32, draw: impl FnOnce(&mut Scene)) -> Scene {
    let see_through = SEE_THROUGH
        .load(std::sync::atomic::Ordering::Relaxed)
        .then(|| *SURFACE.lock().unwrap_or_else(|p| p.into_inner()));
    let scale = f64::from_bits(SCALE.load(std::sync::atomic::Ordering::Relaxed));
    record_with(width, height, see_through, scale, draw)
}

/// [`record`], told what the window is instead of reading it.
fn record_with(
    width: u32,
    height: u32,
    see_through: Option<Surface>,
    scale: f64,
    draw: impl FnOnce(&mut Scene),
) -> Scene {
    let mut scene = record_page(width, height, see_through, scale, draw);
    // `backdrop-filter`: done on the recording, for both painters.
    anyrender_vello_cpu::backdrop::resolve(&mut scene, width, height);
    scene
}

fn record_page(
    width: u32,
    height: u32,
    see_through: Option<Surface>,
    scale: f64,
    draw: impl FnOnce(&mut Scene),
) -> Scene {
    let mut scene = Scene::new();
    if let Some(surface) = see_through {
        let whole = Rect::new(0.0, 0.0, width as f64, height as f64);
        let radius = surface.radius * scale;
        if radius > 0.0 {
            scene.push_clip_layer(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                &whole.to_rounded_rect(radius),
            );
        }
        if let Some((r, g, b, a)) = surface.tint {
            scene.fill(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                peniko::Color::from_rgba8(r, g, b, a),
                None,
                &whole,
                anyrender::AntiAliasing::Enabled,
            );
        }
        if surface.glass {
            sheen(&mut scene, whole);
        }
        draw(&mut scene);
        if surface.glass {
            rim(&mut scene, whole, radius, scale);
        }
        if radius > 0.0 {
            scene.pop_layer();
        }
        return scene;
    }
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

/// Glass, under the page: light falling on the top of the pane, fading
/// out before its middle.
fn sheen(scene: &mut Scene, whole: Rect) {
    let light =
        peniko::Gradient::new_linear((0.0, 0.0), (0.0, whole.height() * 0.45)).with_stops([
            peniko::Color::from_rgba8(255, 255, 255, 30),
            peniko::Color::from_rgba8(255, 255, 255, 0),
        ]);
    scene.fill(
        peniko::Fill::NonZero,
        Affine::IDENTITY,
        peniko::BrushRef::from(&light),
        None,
        &whole,
        anyrender::AntiAliasing::Enabled,
    );
}

/// Glass, over the page: the bright edge of a pane, strongest where the
/// light comes from (top left), faint along the sides, catching again at
/// the bottom right.
fn rim(scene: &mut Scene, whole: Rect, radius: f64, scale: f64) {
    let width = scale.max(1.0);
    let edge = whole.inset(-width / 2.0);
    let light = peniko::Gradient::new_linear((0.0, 0.0), (whole.width(), whole.height()))
        .with_stops([
            (0.0, peniko::Color::from_rgba8(255, 255, 255, 150)),
            (0.45, peniko::Color::from_rgba8(255, 255, 255, 28)),
            (1.0, peniko::Color::from_rgba8(255, 255, 255, 80)),
        ]);
    scene.stroke(
        &kurbo::Stroke::new(width),
        Affine::IDENTITY,
        peniko::BrushRef::from(&light),
        None,
        &edge.to_rounded_rect((radius - width / 2.0).max(0.0)),
        anyrender::AntiAliasing::Enabled,
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn shift_moves_a_box_s_pixels_and_leaves_the_rest() {
        // A 4x4 buffer of one-byte-tagged pixels; the box is x 1..3, y 0..4.
        let mut buffer: Vec<u8> = (0..16u8).flat_map(|i| [i, 0, 0, 0]).collect();
        super::shift(&mut buffer, 4, kurbo::Rect::new(1.0, 0.0, 3.0, 4.0), 0, -1);
        let tags: Vec<u8> = buffer.chunks(4).map(|p| p[0]).collect();
        // Rows 1..4 of the box moved up one; its last row is left as it was.
        assert_eq!(
            tags,
            [0, 5, 6, 3, 4, 9, 10, 7, 8, 13, 14, 11, 12, 13, 14, 15]
        );
        super::shift(&mut buffer, 4, kurbo::Rect::new(1.0, 0.0, 3.0, 4.0), 1, 0);
        let tags: Vec<u8> = buffer.chunks(4).map(|p| p[0]).collect();
        assert_eq!(tags[..4], [0, 5, 5, 3]);
    }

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
        let painted = painter.paint(square(30.0, red), 100, 100, 1, &mut whole);
        assert!(matches!(painted, Painted::Part(_)), "a part");
        // Put the parts in place, then compare with a whole frame of the same scene.
        for (r, pixels) in painter.parts(&painted) {
            let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
            for (row, line) in pixels.chunks_exact(rw * 4).enumerate() {
                let at = ((y0 + row) * 100 + x0) * 4;
                whole[at..at + rw * 4].copy_from_slice(line);
            }
        }
        let mut fresh = Painter::new();
        let mut expected = vec![0u8; 100 * 100 * 4];
        fresh.paint(square(30.0, red), 100, 100, 0, &mut expected);
        assert!(
            whole == expected,
            "the window after the part equals a whole repaint"
        );
    }

    /// `Config::tint` and `Config::corner_radius`, painted by the engine:
    /// the corner is see-through, the middle is the tint, and a page that
    /// paints to the edge is clipped by the rounded corner too.
    #[test]
    fn a_tinted_rounded_window_is_clear_at_its_corners_and_tinted_inside() {
        let surface = Surface {
            tint: Some((40, 40, 40, 160)),
            radius: 10.0,
            glass: false,
        };
        let scene = record_with(40, 40, Some(surface), 2.0, |s| {
            s.fill(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                peniko::Color::from_rgba8(255, 0, 0, 255),
                None,
                &Rect::new(0.0, 0.0, 40.0, 4.0),
                anyrender::AntiAliasing::Enabled,
            );
        });
        let mut pixels = vec![0u8; 40 * 40 * 4];
        Painter::new().paint(scene, 40, 40, 0, &mut pixels);
        let at = |x: usize, y: usize| &pixels[(y * 40 + x) * 4..(y * 40 + x) * 4 + 4];
        assert_eq!(
            at(0, 0)[3],
            0,
            "the corner, 20 px of radius at scale 2, is clear"
        );
        assert_eq!(at(0, 39)[3], 0, "every corner");
        assert_eq!(at(20, 1)[3], 255, "the page's red, inside the shape");
        assert_eq!(at(20, 20)[3], 160, "the tint under the page");
        assert!(at(20, 20)[0] > 0, "{:?}", at(20, 20));
    }

    /// `Config::glass`: a bright rim at the edge, brighter at the top left
    /// than along the sides, and over the page; a sheen under the page at
    /// the top, none at the bottom.
    #[test]
    fn a_glass_window_has_a_bright_rim_over_the_page_and_a_sheen_at_the_top() {
        let surface = Surface {
            tint: Some((0, 0, 0, 100)),
            radius: 0.0,
            glass: true,
        };
        let scene = record_with(40, 40, Some(surface), 1.0, |s| {
            s.fill(
                peniko::Fill::NonZero,
                Affine::IDENTITY,
                peniko::Color::from_rgba8(0, 0, 255, 255),
                None,
                &Rect::new(0.0, 0.0, 40.0, 4.0),
                anyrender::AntiAliasing::Enabled,
            );
        });
        let mut pixels = vec![0u8; 40 * 40 * 4];
        Painter::new().paint(scene, 40, 40, 0, &mut pixels);
        let at = |x: usize, y: usize| pixels[(y * 40 + x) * 4..(y * 40 + x) * 4 + 4].to_vec();
        assert!(
            at(1, 0)[0] > 60,
            "the rim lights the page's blue edge: {:?}",
            at(1, 0)
        );
        assert!(
            at(1, 0)[0] > at(39, 20)[0],
            "top left brighter than the side"
        );
        assert!(
            at(20, 6)[0] > at(20, 30)[0],
            "sheen at the top: {:?} {:?}",
            at(20, 6),
            at(20, 30)
        );
        assert_eq!(at(20, 30)[0], 0, "no sheen low down");
    }

    #[test]
    fn an_opaque_window_still_has_its_white_and_no_clip() {
        let scene = record_with(4, 4, None, 1.0, |_| {});
        let mut pixels = vec![0u8; 4 * 4 * 4];
        Painter::new().paint(scene, 4, 4, 0, &mut pixels);
        assert_eq!(&pixels[0..4], &[255, 255, 255, 255]);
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
    fn anchored_pairs_are_equal_and_in_order() {
        let mut seed = 7u64;
        let mut next = |n: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        let list = |next: &mut dyn FnMut(u64) -> u64| {
            record(400, 300, |s| {
                for _ in 0..1500 {
                    let (x, y) = (next(390) as f64, next(290) as f64);
                    fill(s, Rect::new(x, y, x + 5.0, y + 5.0), peniko::Color::BLACK);
                }
            })
        };
        let a = list(&mut next);
        let mut b = Scene::new();
        b.commands = a.commands.clone();
        for _ in 0..900 {
            let at = next(b.commands.len() as u64) as usize;
            b.commands.remove(at);
        }
        b.commands
            .extend(list(&mut next).commands.into_iter().take(500));
        let pairs = anchored_pairs(&a.commands, &b.commands, 0);
        assert!(pairs.len() > 500, "anchors found: {}", pairs.len());
        for w in pairs.windows(2) {
            assert!(w[0].0 < w[1].0 && w[0].1 < w[1].1, "{w:?}");
        }
        assert!(pairs.iter().all(|&(i, j)| a.commands[i] == b.commands[j]));
    }

    #[test]
    fn many_small_changes_on_two_sides_stay_two_parts() {
        let mut rects: Vec<Rect> = (0..100)
            .map(|i| {
                let x = if i % 2 == 0 { 0.0 } else { 900.0 } + (i % 10) as f64;
                Rect::new(x, i as f64 * 5.0, x + 50.0, i as f64 * 5.0 + 4.0)
            })
            .collect();
        coalesce(&mut rects, MAX_PARTS);
        assert_eq!(rects.len(), 2, "{rects:?}");
        assert!(rects.iter().all(|r| r.width() < 100.0), "{rects:?}");
    }

    #[test]
    fn two_far_changes_are_painted_apart() {
        let scene = |dark: bool| {
            record(400, 300, |s| {
                let c = if dark {
                    peniko::Color::BLACK
                } else {
                    peniko::Color::WHITE
                };
                fill(s, Rect::new(0.0, 0.0, 100.0, 300.0), c);
                fill(s, Rect::new(300.0, 0.0, 400.0, 300.0), c);
            })
        };
        let parts = changed_parts(&scene(false), &scene(true), 400.0, 300.0).expect("a change");
        assert_eq!(parts.len(), 2, "{parts:?}");
        let mut painter = Painter::new();
        let mut whole = vec![0u8; 400 * 300 * 4];
        painter.paint(scene(false), 400, 300, 0, &mut whole);
        let painted = painter.paint(scene(true), 400, 300, 1, &mut whole);
        assert!(
            matches!(&painted, Painted::Part(p) if p.len() == 2),
            "half the window, apart"
        );
        for (r, pixels) in painter.parts(&painted) {
            let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
            for (row, line) in pixels.chunks_exact(rw * 4).enumerate() {
                let at = ((y0 + row) * 400 + x0) * 4;
                whole[at..at + rw * 4].copy_from_slice(line);
            }
        }
        let mut expected = vec![0u8; 400 * 300 * 4];
        Painter::new().paint(scene(true), 400, 300, 0, &mut expected);
        assert!(whole == expected, "the parts give the whole frame's pixels");
    }

    #[test]
    fn many_changes_inside_a_wide_clip_damage_only_what_they_draw() {
        let scene = |shift: f64| {
            record(400, 300, |s| {
                s.push_clip_layer(
                    peniko::Fill::NonZero,
                    Affine::IDENTITY,
                    &Rect::new(-1e5, 0.0, 200.0, 1e5),
                );
                for i in 0..(MAX_EDITS + 50) {
                    let x = 10.0 + (i % 50) as f64 + shift;
                    fill(s, Rect::new(x, 10.0, x + 1.0, 20.0), peniko::Color::BLACK);
                }
                s.pop_layer();
            })
        };
        let area = changed(&scene(0.0), &scene(0.5), 400.0, 300.0).expect("a change");
        assert!(area.x1 <= 64.0 && area.y1 <= 24.0, "{area:?}");
    }

    #[test]
    fn a_change_inside_a_viewport_wide_isolation_layer_stays_small() {
        let scene = |dark: bool| {
            record(400, 300, |s| {
                s.push_layer(
                    peniko::Fill::NonZero,
                    peniko::BlendMode::default(),
                    if dark { 0.9 } else { 1.0 - f32::EPSILON },
                    Affine::IDENTITY,
                    &Rect::new(0.0, 0.0, 120.0, 60.0),
                    None,
                    None,
                );
                s.push_layer(
                    peniko::Fill::NonZero,
                    peniko::BlendMode::default(),
                    1.0 - f32::EPSILON,
                    Affine::IDENTITY,
                    &Rect::new(-2.0, -2.0, 402.0, 302.0),
                    None,
                    None,
                );
                fill(s, Rect::new(10.0, 10.0, 60.0, 30.0), peniko::Color::BLACK);
                s.pop_layer();
                s.pop_layer();
            })
        };
        let area = changed(&scene(false), &scene(true), 400.0, 300.0).expect("a change");
        assert!(area.x1 <= 64.0 && area.y1 <= 34.0, "{area:?}");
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
            let area = changed_parts(&a, &b, 64.0, 64.0);
            let (pa, pb) = (pixels(build(&old)), pixels(build(&ops)));
            for y in 0..64 {
                for x in 0..64 {
                    let inside = area.as_ref().is_some_and(|parts| {
                        parts
                            .iter()
                            .any(|r| r.contains(kurbo::Point::new(x as f64 + 0.5, y as f64 + 0.5)))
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

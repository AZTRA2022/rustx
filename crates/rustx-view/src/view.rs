//! The tree laid out (Taffy, Parley for text) and drawn (an anyrender scene,
//! rasterised by Vello on the CPU).

use std::borrow::Cow;

use anyrender::PaintScene;
use kurbo::{Affine, BezPath, Rect, RoundedRect, Stroke};
use parley::{FontContext, FontFamily, FontWeight, LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty};
use peniko::{Color, Fill};
use taffy::prelude::*;

use crate::style::{self, Computed, Inherited};
use crate::tree::{Id, Tree};

/// A text brush: the run's color, and the element events go to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ink {
    pub color: Color,
    pub node: Id,
}

impl Default for Ink {
    fn default() -> Self {
        Self { color: Color::BLACK, node: 0 }
    }
}

/// A piece of text in one style, inside a block of text.
struct Run {
    text: String,
    style: Inherited,
    node: Id,
}

/// What a Taffy leaf holds.
enum Leaf {
    Text(Vec<Run>),
    Svg(Id),
}

/// One drawn box, in window coordinates.
pub struct Placed {
    pub node: Id,
    pub rect: Rect,
    pub style: Computed,
    content: Content,
}

enum Content {
    Box,
    Text(parley::Layout<Ink>, Rect),
    Svg,
}

pub struct View {
    fonts: FontContext,
    layouts: LayoutContext<Ink>,
    pub placed: Vec<Placed>,
}

impl Default for View {
    fn default() -> Self {
        Self::new()
    }
}

fn text_layout(fonts: &mut FontContext, layouts: &mut LayoutContext<Ink>, runs: &[Run], width: Option<f32>) -> parley::Layout<Ink> {
    let text: String = runs.iter().map(|r| r.text.as_str()).collect();
    let first = runs.first().map(|r| &r.style);
    let mut b = layouts.ranged_builder(fonts, &text, 1.0, true);
    if let Some(s) = first {
        push_style(&mut b, s, runs[0].node, None);
    }
    let mut at = 0;
    for r in runs {
        let range = at..at + r.text.len();
        push_style(&mut b, &r.style, r.node, Some(range));
        at += r.text.len();
    }
    let mut layout = b.build(&text);
    layout.break_all_lines(width);
    layout
}

fn push_style(b: &mut parley::RangedBuilder<'_, Ink>, s: &Inherited, node: Id, range: Option<std::ops::Range<usize>>) {
    let family = if s.monospace { "ui-monospace, monospace".to_string() } else { s.font_family.clone() };
    let props: [StyleProperty<'static, Ink>; 6] = [
        StyleProperty::FontFamily(FontFamily::Source(Cow::Owned(family))),
        StyleProperty::FontSize(s.font_size),
        StyleProperty::FontWeight(FontWeight::new(s.font_weight)),
        StyleProperty::LetterSpacing(s.letter_spacing),
        StyleProperty::LineHeight(match s.line_height {
            Some(h) => LineHeight::Absolute(h),
            None => LineHeight::FontSizeRelative(1.2),
        }),
        StyleProperty::Brush(Ink { color: s.color, node }),
    ];
    for p in props {
        match &range {
            Some(r) => b.push(p, r.clone()),
            None => b.push_default(p),
        }
    }
}

impl View {
    pub fn new() -> Self {
        Self { fonts: FontContext::new(), layouts: LayoutContext::new(), placed: Vec::new() }
    }

    /// Lay the tree out for a window of `size` and record what to draw.
    pub fn layout(&mut self, tree: &Tree, size: (f32, f32)) {
        let mut taffy: TaffyTree<usize> = TaffyTree::new();
        let mut leaves: Vec<Leaf> = Vec::new();
        let mut styled: Vec<(taffy::NodeId, Id, Computed)> = Vec::new();
        let body = tree.body();
        let root_style = style::compute("body", "margin:0;min-height:100vh", &Inherited::default(), size);
        let root = build(tree, body, root_style, &mut taffy, &mut leaves, &mut styled, size);
        let (fonts, layouts) = (&mut self.fonts, &mut self.layouts);
        let _ = taffy.compute_layout_with_measure(
            root,
            Size { width: AvailableSpace::Definite(size.0), height: AvailableSpace::Definite(size.1) },
            |input, _node, ctx, _style| {
                let Some(&mut i) = ctx else { return taffy::LayoutOutput::from_outer_size(Size::ZERO) };
                match &leaves[i] {
                    Leaf::Text(runs) => {
                        let width = input.known_dimensions.width.or(match input.available_space.width {
                            AvailableSpace::Definite(w) => Some(w),
                            AvailableSpace::MinContent => Some(0.0),
                            AvailableSpace::MaxContent => None,
                        });
                        let l = text_layout(fonts, layouts, runs, width);
                        taffy::LayoutOutput::from_outer_size(Size {
                            width: input.known_dimensions.width.unwrap_or(l.width().ceil()),
                            height: input.known_dimensions.height.unwrap_or(l.height().ceil()),
                        })
                    }
                    Leaf::Svg(n) => {
                        let node = tree.get(*n);
                        let w = node.attr("width").and_then(|v| v.parse().ok()).unwrap_or(16.0);
                        let h = node.attr("height").and_then(|v| v.parse().ok()).unwrap_or(16.0);
                        taffy::LayoutOutput::from_outer_size(Size { width: w, height: h })
                    }
                }
            },
        );
        // Absolute positions, in tree order.
        self.placed.clear();
        let mut origin = std::collections::HashMap::new();
        origin.insert(root, (0.0f64, 0.0f64));
        let mut order = vec![root];
        while let Some(t) = order.pop() {
            let l = taffy.layout(t).expect("laid out");
            let (px, py) = origin[&t];
            let (x, y) = (px + l.location.x as f64, py + l.location.y as f64);
            for &c in taffy.children(t).unwrap_or_default().iter().rev() {
                origin.insert(c, (x, y));
                order.push(c);
            }
            origin.insert(t, (x - l.location.x as f64, y - l.location.y as f64));
            let rect = Rect::new(x, y, x + l.size.width as f64, y + l.size.height as f64);
            let ctx = taffy.get_node_context(t).copied();
            let Some(&(_, node, ref computed)) = styled.iter().find(|(n, _, _)| *n == t) else { continue };
            let content = match ctx.map(|i| &leaves[i]) {
                Some(Leaf::Text(runs)) => {
                    let pad = (l.padding.left + l.border.left) as f64;
                    let top = (l.padding.top + l.border.top) as f64;
                    let inner = l.size.width - l.padding.left - l.padding.right - l.border.left - l.border.right;
                    let layout = text_layout(&mut self.fonts, &mut self.layouts, runs, Some(inner.max(0.0) + 0.5));
                    Content::Text(layout, Rect::new(x + pad, y + top, x + pad + inner as f64, rect.y1))
                }
                Some(Leaf::Svg(_)) => Content::Svg,
                None => Content::Box,
            };
            self.placed.push(Placed { node, rect, style: computed.clone(), content });
        }
        // Positioned layers above: stable, so tree order stays within one.
        self.placed.sort_by_key(|p| p.style.z_index);
    }

    /// The deepest drawn element under a point.
    pub fn hit(&self, _tree: &Tree, x: f64, y: f64) -> Option<Id> {
        let p = kurbo::Point::new(x, y);
        for placed in self.placed.iter().rev() {
            if !placed.rect.contains(p) {
                continue;
            }
            if let Content::Text(layout, at) = &placed.content {
                // The run under the point, so a click on a `<span>` is its own.
                for line in layout.lines() {
                    for item in line.items() {
                        if let PositionedLayoutItem::GlyphRun(g) = item {
                            let m = line.metrics();
                            let r = Rect::new(
                                at.x0 + g.offset() as f64,
                                at.y0 + m.block_min_coord as f64,
                                at.x0 + (g.offset() + g.advance()) as f64,
                                at.y0 + m.block_max_coord as f64,
                            );
                            if r.contains(p) {
                                return Some(g.style().brush.node);
                            }
                        }
                    }
                }
            }
            return Some(placed.node);
        }
        None
    }

    pub fn paint(&self, tree: &Tree, scene: &mut impl PaintScene, background: Color, base: Affine) {
        let (w, h) = self.placed.first().map_or((0.0, 0.0), |p| (p.rect.width(), p.rect.height()));
        scene.fill(Fill::NonZero, base, background, None, &Rect::new(0.0, 0.0, w.max(1e4), h.max(1e4)), anyrender::AntiAliasing::Enabled);
        for p in &self.placed {
            let s = &p.style;
            if s.opacity < 1.0 {
                scene.push_layer(Fill::NonZero, peniko::BlendMode::default(), s.opacity, base, &p.rect, None, None);
            }
            let radius = s.radius.min(p.rect.width() / 2.0).min(p.rect.height() / 2.0);
            let shape = RoundedRect::from_rect(p.rect, radius);
            if let Some(bg) = s.background {
                scene.fill(Fill::NonZero, base, bg, None, &shape, anyrender::AntiAliasing::Enabled);
            }
            let bw = match s.layout.border.top.into_raw().tag() == taffy::CompactLength::LENGTH_TAG {
                true => s.layout.border.top.into_raw().value() as f64,
                false => 0.0,
            };
            if bw > 0.0 {
                let inset = RoundedRect::from_rect(p.rect.inset(-bw / 2.0), (radius - bw / 2.0).max(0.0));
                scene.stroke(&Stroke::new(bw), base, s.border_color, None, &inset, anyrender::AntiAliasing::Enabled);
            }
            match &p.content {
                Content::Text(layout, at) => draw_text(scene, layout, base * Affine::translate((at.x0, at.y0))),
                Content::Svg => draw_svg(scene, tree, p.node, p.rect, s, base),
                Content::Box => {}
            }
            if s.opacity < 1.0 {
                scene.pop_layer();
            }
        }
    }
}

/// The tree under `node` into Taffy nodes; returns the node made.
fn build(
    tree: &Tree,
    node: Id,
    computed: Computed,
    taffy: &mut TaffyTree<usize>,
    leaves: &mut Vec<Leaf>,
    styled: &mut Vec<(taffy::NodeId, Id, Computed)>,
    viewport: (f32, f32),
) -> taffy::NodeId {
    let n = tree.get(node);
    if n.tag == "svg" {
        leaves.push(Leaf::Svg(node));
        let t = taffy.new_leaf_with_context(computed.layout.clone(), leaves.len() - 1).expect("taffy");
        styled.push((t, node, computed));
        return t;
    }
    // A block whose children all flow as text is one Parley layout.
    let all_inline = n.children.iter().all(|&c| flows(tree, c, &computed.text, viewport));
    if all_inline && !n.children.is_empty() && computed.layout.display == Display::Block {
        let mut runs = Vec::new();
        collect_runs(tree, node, &computed.text, viewport, &mut runs);
        leaves.push(Leaf::Text(runs));
        let t = taffy.new_leaf_with_context(computed.layout.clone(), leaves.len() - 1).expect("taffy");
        styled.push((t, node, computed));
        return t;
    }
    let mut kids = Vec::new();
    let mut pending: Vec<Run> = Vec::new();
    let flush = |pending: &mut Vec<Run>, kids: &mut Vec<taffy::NodeId>, taffy: &mut TaffyTree<usize>, leaves: &mut Vec<Leaf>, styled: &mut Vec<(taffy::NodeId, Id, Computed)>| {
        if pending.iter().all(|r| r.text.trim().is_empty()) {
            pending.clear();
            return;
        }
        let anonymous = style::compute("span", "", &computed.text, viewport);
        leaves.push(Leaf::Text(std::mem::take(pending)));
        let t = taffy.new_leaf_with_context(Style::default(), leaves.len() - 1).expect("taffy");
        styled.push((t, node, Computed { background: None, radius: 0.0, ..anonymous }));
        kids.push(t);
    };
    for &c in &n.children {
        if flows(tree, c, &computed.text, viewport) {
            collect_runs(tree, c, &computed.text, viewport, &mut pending);
            continue;
        }
        flush(&mut pending, &mut kids, taffy, leaves, styled);
        let child = tree.get(c);
        let cs = style::compute(&child.tag, child.attr("style").unwrap_or(""), &computed.text, viewport);
        if cs.hidden {
            continue;
        }
        kids.push(build(tree, c, cs, taffy, leaves, styled, viewport));
    }
    flush(&mut pending, &mut kids, taffy, leaves, styled);
    let t = taffy.new_with_children(computed.layout.clone(), &kids).expect("taffy");
    styled.push((t, node, computed));
    t
}

/// Whether a node flows as text in its parent's line: text, or an inline
/// element with nothing but text-flowing children.
fn flows(tree: &Tree, id: Id, parent: &Inherited, viewport: (f32, f32)) -> bool {
    let n = tree.get(id);
    if n.is_text() {
        return true;
    }
    let s = style::compute(&n.tag, n.attr("style").unwrap_or(""), parent, viewport);
    s.inline && !s.hidden && n.tag != "svg" && n.children.iter().all(|&c| flows(tree, c, &s.text, viewport))
}

fn collect_runs(tree: &Tree, id: Id, parent: &Inherited, viewport: (f32, f32), runs: &mut Vec<Run>) {
    let n = tree.get(id);
    if n.is_text() {
        runs.push(Run { text: n.text.clone(), style: parent.clone(), node: n.parent.unwrap_or(id) });
        return;
    }
    let s = style::compute(&n.tag, n.attr("style").unwrap_or(""), parent, viewport);
    if s.hidden {
        return;
    }
    for &c in &n.children {
        let before = runs.len();
        collect_runs(tree, c, &s.text, viewport, runs);
        for r in &mut runs[before..] {
            if tree.get(r.node).is_text() || r.node == id {
                r.node = id;
            }
        }
    }
}

fn draw_text(scene: &mut impl PaintScene, layout: &parley::Layout<Ink>, at: Affine) {
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(g) = item else { continue };
            let run = g.run();
            let ink = g.style().brush;
            scene.draw_glyphs(
                run.font(),
                run.font_size(),
                anyrender::GlyphPixelSnap::Hinted,
                bytemuck::cast_slice(run.normalized_coords()),
                kurbo::Vec2::ZERO,
                Fill::NonZero,
                ink.color,
                1.0,
                at,
                None,
                g.positioned_glyphs().map(|p| anyrender::Glyph { id: p.id as _, x: p.x, y: p.y }),
                anyrender::AntiAliasing::Enabled,
            );
        }
    }
}

/// `<svg viewBox><path d/></svg>`: the paths, filled or stroked as the
/// element and its paths say, scaled from the view box to the box.
fn draw_svg(scene: &mut impl PaintScene, tree: &Tree, id: Id, rect: Rect, s: &Computed, base: Affine) {
    let svg = tree.get(id);
    let view: Vec<f64> = svg
        .attr("viewBox")
        .map(|v| v.split([' ', ',']).filter_map(|p| p.parse().ok()).collect())
        .unwrap_or_default();
    let (vx, vy, vw, vh) = match view.as_slice() {
        [a, b, c, d] => (*a, *b, *c, *d),
        _ => (0.0, 0.0, rect.width(), rect.height()),
    };
    let to_box = base * Affine::translate((rect.x0, rect.y0)) * Affine::scale_non_uniform(rect.width() / vw, rect.height() / vh) * Affine::translate((-vx, -vy));
    let current = s.text.color;
    let paint_of = |v: Option<&str>| -> Option<Color> {
        match v {
            None | Some("none") => None,
            Some(v) => style::color(v, current),
        }
    };
    let fill = paint_of(svg.attr("fill").or(Some("black")));
    let stroke = paint_of(svg.attr("stroke"));
    let width: f64 = svg.attr("stroke-width").or(svg.attr("strokeWidth")).and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let mut stack: Vec<Id> = svg.children.clone();
    while let Some(c) = stack.pop() {
        let child = tree.get(c);
        stack.extend(child.children.iter().copied());
        let Some(d) = child.attr("d") else { continue };
        let Ok(path) = BezPath::from_svg(d) else { continue };
        let fill = if child.attr("fill").is_some() { paint_of(child.attr("fill")) } else { fill };
        let stroke = if child.attr("stroke").is_some() { paint_of(child.attr("stroke")) } else { stroke };
        if let Some(f) = fill {
            scene.fill(Fill::NonZero, to_box, f, None, &path, anyrender::AntiAliasing::Enabled);
        }
        if let Some(sc) = stroke {
            let style = Stroke::new(width).with_caps(kurbo::Cap::Round).with_join(kurbo::Join::Round);
            scene.stroke(&style, to_box, sc, None, &path, anyrender::AntiAliasing::Enabled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_button_is_laid_out_and_a_click_on_its_text_finds_it() {
        let mut tree = Tree::new(&["app".into()]);
        tree.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["sa", 2, "style", "display:flex;gap:10px;padding:20px"]),
            json!(["el", 3, "button"]),
            json!(["sa", 3, "style", "width:100px;height:40px"]),
            json!(["tx", 4, "add one"]),
            json!(["ap", 3, 4]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
            json!(["on", 3, "click"]),
        ]);
        let mut view = View::new();
        view.layout(&tree, (400.0, 300.0));
        let button = tree.of_runtime(3).unwrap();
        let placed = view.placed.iter().find(|p| p.node == button).unwrap();
        assert_eq!(placed.rect, Rect::new(20.0, 20.0, 120.0, 60.0));
        let hit = view.hit(&tree, 70.0, 40.0).unwrap();
        assert_eq!(tree.listener(hit, "click"), Some((button, 3)));
        assert_eq!(view.hit(&tree, 300.0, 250.0).and_then(|n| tree.listener(n, "click")), None);
    }
}

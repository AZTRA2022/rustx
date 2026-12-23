//! `<rx-editor>`: a rich text editor drawn by the engine, the document and
//! commands of `rustx_ui::editor` laid out block by block with Parley.
//!
//! The page writes `<rx-editor value={html} onInput={…}>`; every change
//! sends `input` with the document as HTML in `value`. Buttons with
//! `data-rx-command="bold"` (italic, underline, code, h1, h2, h3,
//! paragraph, bullet, ordered, quote, codeblock, undo, redo, link with
//! `data-rx-href`) act on the editor named by `data-rx-for` (an id), or the
//! last one focused, without taking its focus. Keys are handled here, with
//! no round trip through the page: that is what keeps a key under 2 ms.

use std::borrow::Cow;

use anyrender::PaintScene;
use kurbo::{Affine, Rect};
use parley::{
    FontContext, FontFamily, FontStyle, FontWeight, LayoutContext, LineHeight, StyleProperty,
};
use peniko::{Color, Fill};
use rustx_ui::editor::{Block, BlockKind, Editor, Pos};

use crate::style::Inherited;
use crate::view::Ink;

/// The brush node of rich text: no element, so its own color is drawn.
pub const INK: usize = usize::MAX;

const LINK: Color = Color::from_rgb8(0x25, 0x63, 0xeb);
const SELECTION: Color = Color::from_rgba8(0x33, 0x8c, 0xff, 0x66);

struct Laid {
    /// What was laid out: the block, and the input method's text in it.
    block: Block,
    preedit: Option<(usize, String)>,
    // Boxed: a layout is large, and every key walks all the blocks.
    layout: Box<parley::Layout<Ink>>,
    /// The block as HTML.
    html: String,
    /// An ordered item's number, and it shaped.
    number: Option<(usize, Box<parley::Layout<Ink>>)>,
    /// Top of the block, and the text's left edge, in the editor's box.
    y: f64,
    x: f64,
    height: f64,
}

pub struct Rich {
    pub editor: Editor,
    /// The HTML last sent to the page (or read from it).
    pub html: String,
    /// The page's `value` last read.
    pub seen: String,
    laid: Vec<Laid>,
    width: f32,
    /// The editor's font size, family and color the blocks were shaped in.
    base: Option<(u32, String, [u32; 4])>,
    pub height: f64,
    /// The caret's block when last laid out: an input method's text was there.
    caret_at: usize,
}

fn base_size(kind: BlockKind, size: f32) -> (f32, f32) {
    match kind {
        BlockKind::Heading(1) => (size * 2.0, 700.0),
        BlockKind::Heading(2) => (size * 1.5, 700.0),
        BlockKind::Heading(_) => (size * 1.17, 700.0),
        _ => (size, 400.0),
    }
}

const MONO: &str = "ui-monospace, \"DejaVu Sans Mono\", monospace";

fn shape(
    fonts: &mut FontContext,
    layouts: &mut LayoutContext<Ink>,
    block: &Block,
    preedit: Option<&(usize, String)>,
    base: &Inherited,
    width: f32,
) -> parley::Layout<Ink> {
    let mut text = block.text();
    if let Some((at, p)) = preedit {
        text.insert_str((*at).min(text.len()), p);
    }
    let (size, weight) = base_size(block.kind, base.font_size);
    let mut b = layouts.ranged_builder(fonts, &text, 1.0, true);
    let family = if block.kind == BlockKind::Code {
        MONO.to_string()
    } else {
        base.font_family.clone()
    };
    b.push_default(StyleProperty::FontFamily(FontFamily::Source(Cow::Owned(
        family,
    ))));
    b.push_default(StyleProperty::FontSize(size));
    b.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
    b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(1.4)));
    b.push_default(StyleProperty::Brush(Ink {
        color: base.color,
        node: INK,
    }));
    // Byte ranges in the shown text: after the preedit, shifted by it.
    let shown = |i: usize| match preedit {
        Some((at, p)) if i > *at => i + p.len(),
        _ => i,
    };
    let mut start = 0;
    for s in &block.spans {
        let r = shown(start)..shown(start + s.text.len());
        start += s.text.len();
        let m = &s.marks;
        if m.bold {
            b.push(StyleProperty::FontWeight(FontWeight::new(700.0)), r.clone());
        }
        if m.italic {
            b.push(StyleProperty::FontStyle(FontStyle::Italic), r.clone());
        }
        if m.underline || m.link.is_some() {
            b.push(StyleProperty::Underline(true), r.clone());
        }
        if m.code {
            b.push(
                StyleProperty::FontFamily(FontFamily::Source(Cow::Borrowed(MONO))),
                r.clone(),
            );
        }
        if m.link.is_some() {
            b.push(
                StyleProperty::Brush(Ink {
                    color: LINK,
                    node: INK,
                }),
                r.clone(),
            );
        }
    }
    if let Some((at, p)) = preedit {
        b.push(StyleProperty::Underline(true), *at..*at + p.len());
    }
    let mut layout = b.build(&text);
    layout.break_all_lines(Some(width.max(1.0)));
    layout
}

impl Rich {
    pub fn new(html: &str) -> Rich {
        Rich {
            editor: Editor::from_html(html),
            html: html.to_string(),
            seen: html.to_string(),
            laid: Vec::new(),
            width: 0.0,
            base: None,
            height: 0.0,
            caret_at: 0,
        }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    /// The left inset of a block's text, and the space around it.
    fn inset(kind: BlockKind, size: f64) -> (f64, f64, f64) {
        match kind {
            BlockKind::Bullet | BlockKind::Ordered => (24.0, 0.0, size * 0.2),
            BlockKind::Quote => (14.0, size * 0.3, size * 0.5),
            BlockKind::Code => (10.0, size * 0.5, size * 0.8),
            BlockKind::Heading(_) => (0.0, size * 0.4, size * 0.4),
            BlockKind::Paragraph => (0.0, 0.0, size * 0.5),
        }
    }

    /// Lay the blocks out at `width`; a block that did not change keeps its
    /// shaped text. Returns the height.
    pub fn layout(
        &mut self,
        fonts: &mut FontContext,
        layouts: &mut LayoutContext<Ink>,
        base: &Inherited,
        width: f32,
    ) -> f64 {
        let size = base.font_size as f64;
        let key = (
            base.font_size.to_bits(),
            base.font_family.clone(),
            base.color.components.map(f32::to_bits),
        );
        if (self.width - width).abs() >= 0.5 || self.base.as_ref() != Some(&key) {
            self.laid.clear();
            self.base = Some(key);
        }
        let touched = self.editor.take_touched();
        let caret = self.editor.selection.focus;
        let preedit = |i: usize| {
            self.editor
                .preedit
                .clone()
                .filter(|_| caret.block == i)
                .map(|p| (caret.offset, p))
        };
        let blocks = &self.editor.blocks;
        // The blocks that did not change, from the start and from the end:
        // only those between are shaped again.
        let same = |l: &Laid, i: usize| l.block == blocks[i] && l.preedit == preedit(i);
        let (old, new) = (self.laid.len(), blocks.len());
        // What the editor says no change reached is not compared again; the
        // caret's blocks, old and new, are (an input method's text is there).
        let (start, end) = touched.unwrap_or((usize::MAX, usize::MAX));
        let start = start.min(caret.block).min(self.caret_at);
        let end = end
            .min(new.saturating_sub(caret.block + 1))
            .min(old.saturating_sub(self.caret_at + 1));
        let mut a = start.min(old.min(new));
        while a < old.min(new) && same(&self.laid[a], a) {
            a += 1;
        }
        let mut b = end.min(old.min(new) - a);
        while b < old.min(new) - a && same(&self.laid[old - 1 - b], new - 1 - b) {
            b += 1;
        }
        let fresh: Vec<Laid> = (a..new - b)
            .map(|i| {
                let block = &blocks[i];
                let p = preedit(i);
                let inset = Rich::inset(block.kind, size).0;
                let text_width = (width as f64
                    - inset
                    - if block.kind == BlockKind::Code {
                        10.0
                    } else {
                        0.0
                    }) as f32;
                let layout = shape(fonts, layouts, block, p.as_ref(), base, text_width);
                Laid {
                    html: block.to_html(),
                    block: block.clone(),
                    preedit: p,
                    layout: Box::new(layout),
                    number: None,
                    y: 0.0,
                    x: inset,
                    height: 0.0,
                }
            })
            .collect();
        self.laid.splice(a..old - b, fresh);
        self.caret_at = caret.block;
        // Each block's place, and the numbers of ordered lists.
        let mut y = 0.0;
        let mut count = 0;
        for l in &mut self.laid {
            count = if l.block.kind == BlockKind::Ordered {
                count + 1
            } else {
                0
            };
            if count == 0 {
                l.number = None;
            } else if l.number.as_ref().is_none_or(|n| n.0 != count) {
                let label = Block::new(BlockKind::Paragraph, &format!("{count}."));
                l.number = Some((
                    count,
                    Box::new(shape(fonts, layouts, &label, None, base, 1000.0)),
                ));
            }
            let (_, before, after) = Rich::inset(l.block.kind, size);
            y += before;
            l.y = y;
            l.height = l.layout.height() as f64;
            y += l.height + after;
        }
        self.width = width;
        self.height = y.max(size * 1.4);
        self.height
    }

    /// The document as HTML, from each block's (kept with its layout).
    pub fn to_html(&self) -> String {
        rustx_ui::editor::join_html(self.laid.iter().map(|l| (l.block.kind, l.html.as_str())))
    }

    /// The document position at `(x, y)` in the editor's box.
    pub fn hit(&self, x: f64, y: f64) -> Pos {
        let Some(i) = self
            .laid
            .iter()
            .rposition(|l| y >= l.y)
            .or((!self.laid.is_empty()).then_some(0))
        else {
            return Pos::default();
        };
        let l = &self.laid[i];
        let c = parley::Cursor::from_point(&l.layout, (x - l.x) as f32, (y - l.y) as f32);
        let mut at = c.index();
        if let Some((p_at, p)) = &l.preedit
            && at > *p_at
        {
            at = at.saturating_sub(p.len()).max(*p_at);
        }
        Pos::new(i, at.min(l.block.len()))
    }

    fn shown(&self, p: Pos) -> usize {
        match &self.laid[p.block].preedit {
            Some((at, text)) if p.offset >= *at => p.offset + text.len(),
            _ => p.offset,
        }
    }

    /// The caret's box at `p`, in the editor's box.
    pub fn caret_rect(&self, p: Pos) -> Option<Rect> {
        let l = self.laid.get(p.block)?;
        let g =
            parley::Cursor::from_byte_index(&l.layout, self.shown(p), parley::Affinity::Downstream)
                .geometry(&l.layout, 1.5);
        Some(Rect::new(g.x0 + l.x, g.y0 + l.y, g.x1 + l.x, g.y1 + l.y))
    }

    /// The position a line up or down from `p`, at the same x.
    pub fn vertical(&self, p: Pos, down: bool) -> Pos {
        let Some(r) = self.caret_rect(p) else {
            return p;
        };
        let y = if down { r.y1 + 2.0 } else { r.y0 - 2.0 };
        if y < 0.0 {
            return Pos::new(0, 0);
        }
        if y > self.height {
            let last = self.editor.blocks.len() - 1;
            return Pos::new(last, self.editor.blocks[last].len());
        }
        // Between blocks: the nearest block's edge line.
        let y = match self.laid.iter().find(|l| y < l.y) {
            Some(next) if down && self.laid.iter().all(|l| !(y >= l.y && y < l.y + l.height)) => {
                next.y + 1.0
            }
            _ => y,
        };
        self.hit(r.x0, y)
    }

    /// Paint the blocks that meet `visible` (in the window).
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        scene: &mut impl PaintScene,
        at: Affine,
        visible: Rect,
        base: &Inherited,
        focused: bool,
        caret_on: bool,
        view: &crate::view::View,
    ) {
        let visible = at.inverse().transform_rect_bbox(visible);
        let size = base.font_size as f64;
        let (a, b) = self.editor.selection.ordered();
        for (i, l) in self.laid.iter().enumerate() {
            if l.y + l.height + 8.0 < visible.y0 || l.y - 8.0 > visible.y1 {
                continue;
            }
            let to = at * Affine::translate((l.x, l.y));
            match l.block.kind {
                BlockKind::Quote => {
                    let bar = Rect::new(0.0, l.y, 3.0, l.y + l.height);
                    scene.fill(
                        Fill::NonZero,
                        at,
                        base.color.multiply_alpha(0.3),
                        None,
                        &bar,
                        anyrender::AntiAliasing::Enabled,
                    );
                }
                BlockKind::Code => {
                    let bg = Rect::new(0.0, l.y - 6.0, self.width as f64, l.y + l.height + 6.0);
                    scene.fill(
                        Fill::NonZero,
                        at,
                        base.color.multiply_alpha(0.08),
                        None,
                        &kurbo::RoundedRect::from_rect(bg, 4.0),
                        anyrender::AntiAliasing::Enabled,
                    );
                }
                _ => {}
            }
            if matches!(l.block.kind, BlockKind::Bullet | BlockKind::Ordered) {
                let line = l
                    .layout
                    .lines()
                    .next()
                    .map(|m| m.metrics().baseline as f64)
                    .unwrap_or(size);
                if l.block.kind == BlockKind::Bullet {
                    let dot =
                        kurbo::Circle::new((l.x - 12.0, l.y + line - size * 0.32), size * 0.16);
                    scene.fill(
                        Fill::NonZero,
                        at,
                        base.color,
                        None,
                        &dot,
                        anyrender::AntiAliasing::Enabled,
                    );
                } else if let Some((_, n)) = &l.number {
                    // The number, right-aligned before the text.
                    let w = n.width() as f64;
                    crate::view::draw_text_at(
                        scene,
                        n,
                        at * Affine::translate((l.x - 6.0 - w, l.y)),
                        view,
                    );
                }
            }
            if focused && i >= a.block && i <= b.block && a != b {
                let s = if i == a.block { self.shown(a) } else { 0 };
                let e = if i == b.block {
                    self.shown(b)
                } else {
                    usize::MAX
                };
                let e = e.min(l.block.len() + l.preedit.as_ref().map_or(0, |p| p.1.len()));
                let sel = parley::Selection::new(
                    parley::Cursor::from_byte_index(&l.layout, s, parley::Affinity::Downstream),
                    parley::Cursor::from_byte_index(&l.layout, e, parley::Affinity::Downstream),
                );
                sel.geometry_with(&l.layout, |r, _| {
                    scene.fill(
                        Fill::NonZero,
                        to,
                        SELECTION,
                        None,
                        &Rect::new(r.x0, r.y0, r.x1.max(r.x0 + 4.0), r.y1),
                        anyrender::AntiAliasing::Enabled,
                    );
                });
            }
            crate::view::draw_text_at(scene, &l.layout, to, view);
        }
        if focused
            && caret_on
            && let Some(r) = self.caret_rect(self.editor.selection.focus)
        {
            scene.fill(
                Fill::NonZero,
                at,
                base.color,
                None,
                &r,
                anyrender::AntiAliasing::Enabled,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use kurbo::Affine;
    use rustx_ui::editor::{BlockKind, Editor, Mark, Pos};
    use serde_json::json;

    use crate::tree::Tree;
    use crate::view::View;

    fn page(html: &str, style: &str) -> (Tree, View, usize) {
        let mut tree = Tree::new(&["app".into()]);
        tree.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "rx-editor"]),
            json!(["sa", 2, "value", html]),
            json!(["sa", 2, "style", style]),
            json!(["ap", 1, 2]),
        ]);
        let mut view = View::new();
        view.sheet.add("body{margin:0;font-size:16px}");
        view.layout(&tree, (800.0, 600.0));
        let id = tree.of_runtime(2).unwrap();
        (tree, view, id)
    }

    /// Laid out piece by piece, edit after edit, the editor ends as one laid
    /// out from scratch: same HTML, same heights, same numbers.
    #[test]
    fn laying_out_only_what_changed_ends_as_laying_out_everything() {
        let html =
            "<p>a</p><ol><li>one</li><li>two</li></ol><p>b</p><blockquote>q</blockquote><p>c</p>";
        let (_, mut view, id) = page(html, "display:block;width:300px");
        let at = |b| Pos::new(b, 0);
        // Each edit with its selection, the caret last where it lands.
        type Edit<'a> = (Pos, Pos, &'a dyn Fn(&mut Editor));
        let edits: [Edit; 9] = [
            (at(0), at(0), &|e| e.insert_text("x")),
            (at(1), at(1), &|e| e.enter()),
            (at(2), at(2), &|e| e.delete_backward()),
            (at(4), at(1), &|e| e.set_block(BlockKind::Quote)),
            (at(3), at(3), &|e| e.set_block(BlockKind::Ordered)),
            (at(0), at(0), &|e| {
                e.insert_text("long words that wrap onto more than one line here")
            }),
            (at(5), at(0), &|e| e.toggle_mark(Mark::Bold)),
            (at(2), at(2), &|e| e.set_preedit("é")),
            (at(0), at(0), &|e| {
                e.undo();
                e.undo();
            }),
        ];
        for (n, (anchor, focus, edit)) in edits.iter().enumerate() {
            let r = view.rich.get_mut(&id).unwrap();
            r.editor.select(*anchor, *focus);
            edit(&mut r.editor);
            view.rich_changed(id);
            let seen = |r: &super::Rich| {
                let laid: Vec<_> = r
                    .laid
                    .iter()
                    .map(|l| {
                        (
                            l.block.clone(),
                            l.preedit.clone(),
                            l.number.as_ref().map(|n| n.0),
                            l.y,
                        )
                    })
                    .collect();
                (r.to_html(), r.height, laid)
            };
            let pieces = seen(&view.rich[&id]);
            view.rich.get_mut(&id).unwrap().laid.clear();
            view.rich_changed(id);
            let whole = seen(&view.rich[&id]);
            assert_eq!(pieces.0, whole.0, "after edit {n}");
            assert!((pieces.1 - whole.1).abs() < 0.01, "after edit {n}");
            assert_eq!(pieces.2.len(), whole.2.len());
            for (old, new) in pieces.2.iter().zip(&whole.2) {
                assert_eq!(
                    (&old.0, &old.1, old.2),
                    (&new.0, &new.1, new.2),
                    "after edit {n}"
                );
                assert!((old.3 - new.3).abs() < 0.01, "after edit {n}");
            }
        }
    }

    #[test]
    fn an_editor_lays_its_blocks_out_and_grows_with_them() {
        let (_, mut view, id) = page(
            "<h1>Title</h1><p>one</p><ul><li>a</li><li>b</li></ul>",
            "display:block;width:400px;padding:8px",
        );
        let rect = view.rect_of(id).unwrap();
        let r = &view.rich[&id];
        assert_eq!(r.editor.blocks.len(), 4);
        assert!(r.height > 16.0 * 4.0, "{}", r.height);
        assert!(
            (rect.height() - (r.height + 16.0)).abs() < 1.0,
            "{rect:?} for {}",
            r.height
        );
        assert!((r.width() - 400.0).abs() < 0.5);
        // A click on the second line of text lands in the paragraph.
        let (ox, oy) = view.rich_origin(id).unwrap();
        let line = view.rich[&id].caret_rect(Pos::new(1, 0)).unwrap();
        let p = view.rich_hit(id, ox + 200.0, oy + line.center().y).unwrap();
        assert_eq!(p, Pos::new(1, 3));
        // A new block makes it taller.
        let r = view.rich.get_mut(&id).unwrap();
        r.editor.select(Pos::new(1, 3), Pos::new(1, 3));
        r.editor.enter();
        assert!(view.rich_changed(id));
        // A character does not.
        view.rich.get_mut(&id).unwrap().editor.insert_text("x");
        assert!(!view.rich_changed(id));
    }

    #[test]
    fn the_page_value_replaces_the_document_only_when_the_page_changed_it() {
        let (mut tree, mut view, id) = page("<p>a</p>", "display:block");
        let r = view.rich.get_mut(&id).unwrap();
        r.editor.select(Pos::new(0, 1), Pos::new(0, 1));
        r.editor.insert_text("b");
        r.html = r.editor.to_html();
        // Another layout, the page's value unchanged: the edit stays.
        view.layout(&tree, (800.0, 600.0));
        assert_eq!(view.rich[&id].editor.text(), "ab");
        // The page echoes what was sent: the selection and history stay.
        tree.apply(&[json!(["sa", 2, "value", "<p>ab</p>"])]);
        view.layout(&tree, (800.0, 600.0));
        assert!(view.rich[&id].editor.can_undo());
        // The page sets something else: it is the document now.
        tree.apply(&[json!(["sa", 2, "value", "<p>new</p>"])]);
        view.layout(&tree, (800.0, 600.0));
        assert_eq!(view.rich[&id].editor.text(), "new");
    }

    /// A key in an editor of 200 paragraphs, from the key to its pixels:
    /// the edit, the editor laid out again, the scene recorded and painted.
    #[test]
    fn a_key_is_painted_in_under_two_milliseconds() {
        let html: String = (0..200).map(|i| format!("<p>Paragraph {i}: some <strong>bold</strong> and <em>italic</em> words to wrap over a line or two of the editor's width.</p>")).collect();
        let (tree, mut view, id) = page(&html, "display:block;width:760px");
        let mut painter = crate::damage::Painter::new();
        let mut pixels = vec![0u8; 800 * 600 * 4];
        let mut frame = |view: &View, pixels: &mut Vec<u8>, age: u8| {
            let scene = crate::damage::record(800, 600, |s| view.paint(&tree, s, Affine::IDENTITY));
            let _ = painter.paint(scene, 800, 600, age, pixels);
        };
        frame(&view, &mut pixels, 0);
        view.rich
            .get_mut(&id)
            .unwrap()
            .editor
            .select(Pos::new(3, 12), Pos::new(3, 12));
        view.state.focus = Some(id);
        let mut times = Vec::new();
        for i in 0..300 {
            let t = Instant::now();
            let r = view.rich.get_mut(&id).unwrap();
            if i % 50 == 49 {
                r.editor.toggle_mark(Mark::Bold);
            }
            r.editor.insert_text(if i % 7 == 6 { " " } else { "k" });
            if view.rich_changed(id) {
                view.layout(&tree, (800.0, 600.0));
            }
            let r = view.rich.get_mut(&id).unwrap();
            r.html = r.to_html();
            frame(&view, &mut pixels, 1);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        assert_eq!(
            view.rich[&id].html,
            view.rich[&id].editor.to_html(),
            "the kept HTML is the document's"
        );
        times.sort_by(f64::total_cmp);
        let median = times[times.len() / 2];
        println!(
            "rich editor, 200 paragraphs: key to pixels median {median:.3} ms, worst {:.3} ms",
            times[times.len() - 1]
        );
        if !cfg!(debug_assertions) {
            assert!(median < 2.0, "{median:.3} ms a key");
        }
    }

    /// `cargo test --release -p rustx-view --lib -- --ignored --nocapture
    /// ten_thousand_paragraphs`: open, then a wheel notch at a time.
    #[test]
    #[ignore]
    fn ten_thousand_paragraphs_open_and_scroll() {
        let html: String = (0..10_000)
            .map(|i| format!("<p>Paragraph {i}: some <strong>bold</strong> words.</p>"))
            .collect();
        let t = Instant::now();
        let (tree, mut view, id) = page(&html, "display:block;width:760px");
        let opened = t.elapsed().as_secs_f64() * 1000.0;
        let mut painter = crate::damage::Painter::new();
        let mut pixels = vec![0u8; 800 * 600 * 4];
        let mut frame = |view: &View, pixels: &mut Vec<u8>, age: u8| {
            let scene = crate::damage::record(800, 600, |s| view.paint(&tree, s, Affine::IDENTITY));
            let _ = painter.paint(scene, 800, 600, age, pixels);
        };
        frame(&view, &mut pixels, 0);
        let mut times = Vec::new();
        for _ in 0..200 {
            let t = Instant::now();
            view.scroll_by(&tree, tree.root, kurbo::Vec2::new(0.0, 48.0));
            frame(&view, &mut pixels, 1);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        view.rich
            .get_mut(&id)
            .unwrap()
            .editor
            .select(Pos::new(5000, 3), Pos::new(5000, 3));
        let mut parts = [0.0f64; 3];
        let mut key = 0.0;
        for _ in 0..20 {
            let t = Instant::now();
            let r = view.rich.get_mut(&id).unwrap();
            r.editor.insert_text("x");
            parts[0] += t.elapsed().as_secs_f64() * 50.0;
            let t1 = Instant::now();
            view.rich_changed(id);
            parts[2] += t1.elapsed().as_secs_f64() * 50.0;
            let t2 = Instant::now();
            let r = view.rich.get_mut(&id).unwrap();
            r.html = r.to_html();
            parts[1] += t2.elapsed().as_secs_f64() * 50.0;
            key += t.elapsed().as_secs_f64() * 50.0;
        }
        println!(
            "a key: edit {:.2}, HTML {:.2}, layout {:.2} ms on average",
            parts[0], parts[1], parts[2]
        );
        let rss = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmHWM"))
                    .map(str::to_string)
            })
            .unwrap_or_default();
        println!(
            "10000 paragraphs: open {opened:.1} ms; scroll notch median {:.3} ms, worst {:.3} ms; a key (edit, HTML, layout) {key:.2} ms; {rss}",
            times[100], times[199]
        );
    }
}

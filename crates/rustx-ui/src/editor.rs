//! A rich text document and the commands that edit it: what TipTap did in
//! the page, without `contenteditable` and without a script.
//!
//! The document is a list of blocks (paragraph, heading, list item, quote,
//! code), each a list of spans of text with marks (bold, italic, underline,
//! code, link). Positions are a block and a byte offset in its text. Every
//! command keeps the document normal: adjacent spans with the same marks
//! are one span, and an empty block has no span. Typing is one undo step
//! per run of characters; every other command is a step of its own.
//!
//! The view (`rustx-view`) lays each block out with Parley, turns clicks
//! and arrows into positions, and calls these commands.

use std::time::{Duration, Instant};

/// What a block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BlockKind {
    #[default]
    Paragraph,
    /// `1` to `3`.
    Heading(u8),
    Bullet,
    Ordered,
    Quote,
    Code,
}

/// The marks on a piece of text.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub code: bool,
    pub link: Option<String>,
}

/// A mark that can be switched on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Code,
}

impl Marks {
    fn has(&self, m: Mark) -> bool {
        match m {
            Mark::Bold => self.bold,
            Mark::Italic => self.italic,
            Mark::Underline => self.underline,
            Mark::Code => self.code,
        }
    }

    fn set(&mut self, m: Mark, on: bool) {
        match m {
            Mark::Bold => self.bold = on,
            Mark::Italic => self.italic = on,
            Mark::Underline => self.underline = on,
            Mark::Code => self.code = on,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub marks: Marks,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Block {
    pub kind: BlockKind,
    pub spans: Vec<Span>,
}

impl Block {
    pub fn new(kind: BlockKind, text: &str) -> Block {
        let mut b = Block {
            kind,
            spans: vec![Span {
                text: text.to_string(),
                marks: Marks::default(),
            }],
        };
        b.normalize();
        b
    }

    /// The block's text, without marks.
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    pub fn len(&self) -> usize {
        self.spans.iter().map(|s| s.text.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The block as HTML (`<p>…</p>`, `<li>…</li>`…), without the list
    /// around it: `join_html` puts the lists.
    pub fn to_html(&self) -> String {
        let tag = match self.kind {
            BlockKind::Paragraph => "p".to_string(),
            BlockKind::Heading(n) => format!("h{}", n.clamp(1, 6)),
            BlockKind::Bullet | BlockKind::Ordered => "li".to_string(),
            BlockKind::Quote => "blockquote".to_string(),
            BlockKind::Code => "pre".to_string(),
        };
        let mut out = format!("<{tag}>");
        for s in &self.spans {
            let mut close = String::new();
            if let Some(href) = &s.marks.link {
                out.push_str(&format!("<a href=\"{}\">", escape(href)));
                close.insert_str(0, "</a>");
            }
            for (on, t) in [
                (s.marks.bold, "strong"),
                (s.marks.italic, "em"),
                (s.marks.underline, "u"),
                (s.marks.code, "code"),
            ] {
                if on {
                    out.push_str(&format!("<{t}>"));
                    close.insert_str(0, &format!("</{t}>"));
                }
            }
            out.push_str(&escape(&s.text));
            out.push_str(&close);
        }
        out.push_str(&format!("</{tag}>"));
        out
    }

    /// Merge neighbours with the same marks; drop empty spans.
    fn normalize(&mut self) {
        let mut out: Vec<Span> = Vec::with_capacity(self.spans.len());
        for s in self.spans.drain(..) {
            if s.text.is_empty() {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.marks == s.marks => last.text.push_str(&s.text),
                _ => out.push(s),
            }
        }
        self.spans = out;
    }

    /// Split the spans at `at` (a byte offset): the index of the first span
    /// at or after it.
    fn split_at(&mut self, at: usize) -> usize {
        let mut start = 0;
        for i in 0..self.spans.len() {
            let len = self.spans[i].text.len();
            if at == start {
                return i;
            }
            if at < start + len {
                let tail = self.spans[i].text.split_off(at - start);
                let marks = self.spans[i].marks.clone();
                self.spans.insert(i + 1, Span { text: tail, marks });
                return i + 1;
            }
            start += len;
        }
        self.spans.len()
    }

    /// The marks of the text just before `at` (or just after, at the start).
    fn marks_at(&self, at: usize) -> Marks {
        let mut start = 0;
        for s in &self.spans {
            let end = start + s.text.len();
            if at > start && at <= end {
                return s.marks.clone();
            }
            start = end;
        }
        self.spans
            .first()
            .map(|s| s.marks.clone())
            .unwrap_or_default()
    }

    fn insert(&mut self, at: usize, text: &str, marks: Marks) {
        let i = self.split_at(at);
        self.spans.insert(
            i,
            Span {
                text: text.to_string(),
                marks,
            },
        );
        self.normalize();
    }

    /// Remove the bytes `range`, returning the spans removed.
    fn cut(&mut self, range: std::ops::Range<usize>) -> Vec<Span> {
        let a = self.split_at(range.start);
        let b = self.split_at(range.end);
        let out: Vec<Span> = self.spans.drain(a..b).collect();
        self.normalize();
        out
    }

    /// Apply `f` to the marks of the bytes `range`.
    fn mark_range(&mut self, range: std::ops::Range<usize>, f: &impl Fn(&mut Marks)) {
        if range.is_empty() {
            return;
        }
        let a = self.split_at(range.start);
        let b = self.split_at(range.end);
        for s in &mut self.spans[a..b] {
            f(&mut s.marks);
        }
        self.normalize();
    }

    /// Whether every byte of `range` has `m`.
    fn all_have(&self, range: std::ops::Range<usize>, m: Mark) -> bool {
        let mut start = 0;
        let mut any = false;
        for s in &self.spans {
            let end = start + s.text.len();
            if end > range.start && start < range.end {
                any = true;
                if !s.marks.has(m) {
                    return false;
                }
            }
            start = end;
        }
        any
    }
}

/// A place in the document: a block and a byte offset in its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub block: usize,
    pub offset: usize,
}

impl Pos {
    pub fn new(block: usize, offset: usize) -> Pos {
        Pos { block, offset }
    }
}

/// The selection: where it started and where it ends (the caret).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: Pos,
    pub focus: Pos,
}

impl Selection {
    pub fn caret(at: Pos) -> Selection {
        Selection {
            anchor: at,
            focus: at,
        }
    }

    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.focus
    }

    /// Start and end, in document order.
    pub fn ordered(&self) -> (Pos, Pos) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Typing,
    Other,
}

/// How long a pause in typing ends an undo step.
const TYPING_STEP: Duration = Duration::from_millis(800);

/// The most undo steps kept, and the most bytes of text they may hold.
const UNDO_STEPS: usize = 500;
const UNDO_BYTES: usize = 64 << 20;

/// One undo (or redo) step: the blocks a change reached, as they were, and
/// how many blocks after them it left alone. Undoing puts `blocks` back
/// from `start` to `tail` blocks before the end.
#[derive(Clone, Debug)]
struct Change {
    start: usize,
    blocks: Vec<Block>,
    tail: usize,
    selection: Selection,
}

impl Change {
    fn bytes(&self) -> usize {
        self.blocks
            .iter()
            .map(|b| {
                std::mem::size_of::<Block>()
                    + b.spans
                        .iter()
                        .map(|s| std::mem::size_of::<Span>() + s.text.len())
                        .sum::<usize>()
            })
            .sum::<usize>()
            + std::mem::size_of::<Change>()
    }
}

/// A document being edited: the blocks, the selection, the history.
#[derive(Clone, Debug)]
pub struct Editor {
    pub blocks: Vec<Block>,
    pub selection: Selection,
    /// Marks switched on or off with nothing selected: the next characters
    /// typed take them.
    pub stored: Option<Marks>,
    /// Text an input method is composing, shown at the caret and not yet in
    /// the document.
    pub preedit: Option<String>,
    undo: std::collections::VecDeque<Change>,
    redo: Vec<Change>,
    /// What `undo` holds, in bytes (`Change::bytes`).
    undo_bytes: usize,
    last: Option<(Step, Instant)>,
    /// Bumped by every change of the document (not of the selection).
    pub version: u64,
    /// Since the last [`Editor::take_touched`]: how many blocks at the start
    /// and at the end no change reached. `None`: the document did not change.
    touched: Option<(usize, usize)>,
}

impl Default for Editor {
    fn default() -> Self {
        Editor::new(vec![Block::default()])
    }
}

/// The previous character boundary in `s` before `i`.
fn prev_char(s: &str, i: usize) -> usize {
    s[..i].char_indices().next_back().map_or(0, |(at, _)| at)
}

/// The next character boundary in `s` after `i`.
fn next_char(s: &str, i: usize) -> usize {
    s[i..].chars().next().map_or(i, |c| i + c.len_utf8())
}

impl Editor {
    pub fn new(blocks: Vec<Block>) -> Editor {
        let blocks = if blocks.is_empty() {
            vec![Block::default()]
        } else {
            blocks
        };
        Editor {
            blocks,
            selection: Selection::default(),
            stored: None,
            preedit: None,
            undo: Default::default(),
            redo: Vec::new(),
            undo_bytes: 0,
            last: None,
            version: 0,
            touched: Some((0, 0)),
        }
    }

    /// How many blocks at the start and at the end are as they were at the
    /// last call (`None`: all of them), so a view lays out only the rest.
    pub fn take_touched(&mut self) -> Option<(usize, usize)> {
        self.touched.take()
    }

    fn touch(&mut self, start: usize, end: usize) {
        self.touched = Some(match self.touched {
            Some((a, b)) => (a.min(start), b.min(end)),
            None => (start, end),
        });
    }

    /// A document from plain text: one paragraph a line.
    pub fn from_text(text: &str) -> Editor {
        Editor::new(
            text.split('\n')
                .map(|l| Block::new(BlockKind::Paragraph, l))
                .collect(),
        )
    }

    /// The document as plain text, one line a block.
    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .map(Block::text)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn clamp(&self, p: Pos) -> Pos {
        let block = p.block.min(self.blocks.len() - 1);
        let text = self.blocks[block].text();
        let mut offset = p.offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        Pos { block, offset }
    }

    /// Put the selection, clamped to the document.
    pub fn select(&mut self, anchor: Pos, focus: Pos) {
        self.selection = Selection {
            anchor: self.clamp(anchor),
            focus: self.clamp(focus),
        };
        self.stored = None;
        self.last = None;
    }

    pub fn select_all(&mut self) {
        let last = self.blocks.len() - 1;
        self.select(Pos::new(0, 0), Pos::new(last, self.blocks[last].len()));
    }

    /// Remember the blocks a change is about to reach, for undo.
    fn record(&mut self, step: Step) {
        let now = Instant::now();
        // Every change reaches only the selected blocks, and the one before
        // or after them when a block is joined to its neighbour.
        let (a, b) = self.selection.ordered();
        let len = self.blocks.len();
        let (start, end) = (a.block.saturating_sub(1), (b.block + 2).min(len));
        // Typing goes on in the last step while it stays in the blocks that
        // step kept.
        let joins = step == Step::Typing
            && matches!(self.last, Some((Step::Typing, at)) if now - at < TYPING_STEP)
            && self
                .undo
                .back()
                .is_some_and(|c| c.start <= start && end + c.tail <= len);
        if !joins {
            self.push_undo(Change {
                start,
                blocks: self.blocks[start..end].to_vec(),
                tail: len - end,
                selection: self.selection,
            });
        }
        self.redo.clear();
        self.last = Some((step, now));
        self.version += 1;
        self.touch(start, len - end);
    }

    /// Keep `c`, dropping the oldest steps past `UNDO_STEPS` or `UNDO_BYTES`.
    fn push_undo(&mut self, c: Change) {
        self.undo_bytes += c.bytes();
        self.undo.push_back(c);
        while self.undo.len() > 1
            && (self.undo.len() > UNDO_STEPS || self.undo_bytes > UNDO_BYTES)
            && let Some(old) = self.undo.pop_front()
        {
            self.undo_bytes -= old.bytes();
        }
    }

    /// Put `c`'s blocks back; returns the step that takes it back again.
    fn apply_change(&mut self, c: Change) -> Change {
        let end = self.blocks.len() - c.tail;
        let now: Vec<Block> = self.blocks.splice(c.start..end, c.blocks).collect();
        let back = Change {
            start: c.start,
            blocks: now,
            tail: c.tail,
            selection: self.selection,
        };
        self.selection = c.selection;
        self.last = None;
        self.version += 1;
        self.touch(0, 0);
        back
    }

    /// What the undo history holds, in bytes of text and its bookkeeping.
    pub fn undo_bytes(&self) -> usize {
        self.undo_bytes + self.redo.iter().map(Change::bytes).sum::<usize>()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(c) = self.undo.pop_back() else {
            return false;
        };
        self.undo_bytes -= c.bytes();
        let back = self.apply_change(c);
        self.redo.push(back);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(c) = self.redo.pop() else {
            return false;
        };
        let back = self.apply_change(c);
        self.undo_bytes += back.bytes();
        self.undo.push_back(back);
        true
    }

    /// Remove what is selected; the caret goes where it was.
    fn delete_selection(&mut self) {
        let (a, b) = self.selection.ordered();
        if a == b {
            return;
        }
        if a.block == b.block {
            self.blocks[a.block].cut(a.offset..b.offset);
        } else {
            let len = self.blocks[a.block].len();
            self.blocks[a.block].cut(a.offset..len);
            let mut tail = self.blocks[b.block].clone();
            tail.cut(0..b.offset);
            self.blocks[a.block].spans.extend(tail.spans);
            self.blocks[a.block].normalize();
            self.blocks.drain(a.block + 1..=b.block);
        }
        self.selection = Selection::caret(a);
    }

    /// Type `text` in place of the selection. A new line splits the block.
    pub fn insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.preedit = None;
        self.record(if text.contains('\n') {
            Step::Other
        } else {
            Step::Typing
        });
        let (start, _) = self.selection.ordered();
        let marks = self
            .stored
            .clone()
            .unwrap_or_else(|| self.blocks[start.block].marks_at(start.offset));
        self.delete_selection();
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.split_here();
            }
            let at = self.selection.focus;
            let line = line.strip_suffix('\r').unwrap_or(line);
            self.blocks[at.block].insert(at.offset, line, marks.clone());
            self.selection = Selection::caret(Pos::new(at.block, at.offset + line.len()));
        }
    }

    fn split_here(&mut self) {
        let at = self.selection.focus;
        let block = &mut self.blocks[at.block];
        let i = block.split_at(at.offset);
        let tail: Vec<Span> = block.spans.drain(i..).collect();
        block.normalize();
        // A heading is followed by a paragraph; a list goes on.
        let kind = match block.kind {
            BlockKind::Heading(_) => BlockKind::Paragraph,
            k => k,
        };
        let mut next = Block { kind, spans: tail };
        next.normalize();
        self.blocks.insert(at.block + 1, next);
        self.selection = Selection::caret(Pos::new(at.block + 1, 0));
    }

    /// Enter: split the block at the caret. On an empty list item, a quote or
    /// a code block, leave it for a paragraph instead.
    pub fn enter(&mut self) {
        self.record(Step::Other);
        self.delete_selection();
        let at = self.selection.focus;
        let b = &self.blocks[at.block];
        if b.is_empty()
            && matches!(
                b.kind,
                BlockKind::Bullet | BlockKind::Ordered | BlockKind::Quote
            )
        {
            self.blocks[at.block].kind = BlockKind::Paragraph;
            return;
        }
        self.split_here();
    }

    /// Backspace.
    pub fn delete_backward(&mut self) {
        self.record(Step::Other);
        if !self.selection.is_collapsed() {
            self.delete_selection();
            return;
        }
        let at = self.selection.focus;
        if at.offset > 0 {
            let text = self.blocks[at.block].text();
            let from = prev_char(&text, at.offset);
            self.blocks[at.block].cut(from..at.offset);
            self.selection = Selection::caret(Pos::new(at.block, from));
            return;
        }
        // At the start of a list item, a quote or a heading: it becomes a
        // paragraph first, as editors do.
        if self.blocks[at.block].kind != BlockKind::Paragraph {
            self.blocks[at.block].kind = BlockKind::Paragraph;
            return;
        }
        if at.block > 0 {
            let prev_len = self.blocks[at.block - 1].len();
            let block = self.blocks.remove(at.block);
            self.blocks[at.block - 1].spans.extend(block.spans);
            self.blocks[at.block - 1].normalize();
            self.selection = Selection::caret(Pos::new(at.block - 1, prev_len));
        }
    }

    /// Delete.
    pub fn delete_forward(&mut self) {
        self.record(Step::Other);
        if !self.selection.is_collapsed() {
            self.delete_selection();
            return;
        }
        let at = self.selection.focus;
        let len = self.blocks[at.block].len();
        if at.offset < len {
            let text = self.blocks[at.block].text();
            let to = next_char(&text, at.offset);
            self.blocks[at.block].cut(at.offset..to);
        } else if at.block + 1 < self.blocks.len() {
            let block = self.blocks.remove(at.block + 1);
            self.blocks[at.block].spans.extend(block.spans);
            self.blocks[at.block].normalize();
        }
    }

    /// The selection as byte ranges, block by block.
    fn ranges(&self) -> Vec<(usize, std::ops::Range<usize>)> {
        let (a, b) = self.selection.ordered();
        (a.block..=b.block)
            .map(|i| {
                let start = if i == a.block { a.offset } else { 0 };
                let end = if i == b.block {
                    b.offset
                } else {
                    self.blocks[i].len()
                };
                (i, start..end)
            })
            .collect()
    }

    /// The selected text, a line a block.
    pub fn selected_text(&self) -> String {
        self.ranges()
            .into_iter()
            .map(|(i, r)| self.blocks[i].text()[r].to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Delete the selection, as one undo step.
    pub fn delete_selected(&mut self) {
        if !self.selection.is_collapsed() {
            self.record(Step::Other);
            self.delete_selection();
        }
    }

    /// Whether the selection (or the caret's marks) has `m`.
    pub fn has_mark(&self, m: Mark) -> bool {
        if self.selection.is_collapsed() {
            let at = self.selection.focus;
            return self
                .stored
                .clone()
                .unwrap_or_else(|| self.blocks[at.block].marks_at(at.offset))
                .has(m);
        }
        self.ranges()
            .into_iter()
            .filter(|(_, r)| !r.is_empty())
            .all(|(i, r)| self.blocks[i].all_have(r, m))
    }

    /// Bold, italic, underline or code on the selection: off if all of it has
    /// it, on otherwise. With nothing selected, for the next characters.
    pub fn toggle_mark(&mut self, m: Mark) {
        let on = !self.has_mark(m);
        if self.selection.is_collapsed() {
            let at = self.selection.focus;
            let mut marks = self
                .stored
                .clone()
                .unwrap_or_else(|| self.blocks[at.block].marks_at(at.offset));
            marks.set(m, on);
            self.stored = Some(marks);
            return;
        }
        self.record(Step::Other);
        for (i, r) in self.ranges() {
            self.blocks[i].mark_range(r, &|marks: &mut Marks| marks.set(m, on));
        }
    }

    /// A link on the selection, or none.
    pub fn set_link(&mut self, href: Option<&str>) {
        if self.selection.is_collapsed() {
            return;
        }
        self.record(Step::Other);
        let href = href.map(str::to_string);
        for (i, r) in self.ranges() {
            self.blocks[i].mark_range(r, &|marks: &mut Marks| marks.link = href.clone());
        }
    }

    /// The selected blocks become `kind`, or paragraphs if they all are.
    pub fn set_block(&mut self, kind: BlockKind) {
        self.record(Step::Other);
        let (a, b) = self.selection.ordered();
        let all = (a.block..=b.block).all(|i| self.blocks[i].kind == kind);
        for block in &mut self.blocks[a.block..=b.block] {
            block.kind = if all { BlockKind::Paragraph } else { kind };
        }
    }

    /// Text an input method is composing (shown, not in the document).
    pub fn set_preedit(&mut self, text: &str) {
        self.preedit = (!text.is_empty()).then(|| text.to_string());
    }

    /// The input method's text, inserted once.
    pub fn commit(&mut self, text: &str) {
        self.preedit = None;
        self.insert_text(text);
    }

    /// The caret one character left or right; `extend` keeps the anchor.
    pub fn move_horizontal(&mut self, right: bool, extend: bool) {
        let sel = self.selection;
        if !extend && !sel.is_collapsed() {
            let (a, b) = sel.ordered();
            self.select(if right { b } else { a }, if right { b } else { a });
            return;
        }
        let at = sel.focus;
        let text = self.blocks[at.block].text();
        let to = if right {
            if at.offset < text.len() {
                Pos::new(at.block, next_char(&text, at.offset))
            } else if at.block + 1 < self.blocks.len() {
                Pos::new(at.block + 1, 0)
            } else {
                at
            }
        } else if at.offset > 0 {
            Pos::new(at.block, prev_char(&text, at.offset))
        } else if at.block > 0 {
            Pos::new(at.block - 1, self.blocks[at.block - 1].len())
        } else {
            at
        };
        self.select(if extend { sel.anchor } else { to }, to);
    }

    /// The document as HTML: `p`, `h1`–`h3`, `ul`/`ol` with `li`,
    /// `blockquote`, `pre`, and `strong`, `em`, `u`, `code`, `a`.
    pub fn to_html(&self) -> String {
        let parts: Vec<String> = self.blocks.iter().map(Block::to_html).collect();
        join_html(
            self.blocks
                .iter()
                .map(|b| b.kind)
                .zip(parts.iter().map(String::as_str)),
        )
    }

    /// A document from the HTML `to_html` writes (and simple HTML like it:
    /// `b`, `i` and `br` too). Unknown tags keep their text.
    pub fn from_html(html: &str) -> Editor {
        let mut blocks: Vec<Block> = Vec::new();
        let mut marks = Marks::default();
        let mut list = BlockKind::Bullet;
        let mut current: Option<Block> = None;
        let mut rest = html;
        let flush = |current: &mut Option<Block>, blocks: &mut Vec<Block>| {
            if let Some(mut b) = current.take() {
                b.normalize();
                blocks.push(b);
            }
        };
        while !rest.is_empty() {
            if let Some(tag_body) = rest.strip_prefix('<') {
                let end = tag_body.find('>').unwrap_or(tag_body.len());
                let tag = &tag_body[..end];
                rest = tag_body.get(end + 1..).unwrap_or("");
                let closing = tag.starts_with('/');
                let name = tag
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let block = match name.as_str() {
                    "p" | "div" => Some(BlockKind::Paragraph),
                    "h1" => Some(BlockKind::Heading(1)),
                    "h2" => Some(BlockKind::Heading(2)),
                    "h3" | "h4" | "h5" | "h6" => Some(BlockKind::Heading(3)),
                    "li" => Some(list),
                    "blockquote" => Some(BlockKind::Quote),
                    "pre" => Some(BlockKind::Code),
                    _ => None,
                };
                match (name.as_str(), closing) {
                    ("ul", false) => list = BlockKind::Bullet,
                    ("ol", false) => list = BlockKind::Ordered,
                    ("strong" | "b", c) => marks.bold = !c,
                    ("em" | "i", c) => marks.italic = !c,
                    ("u", c) => marks.underline = !c,
                    ("code", c) => marks.code = !c,
                    ("a", false) => {
                        marks.link = tag.find("href=\"").map(|h| {
                            let v = &tag[h + 6..];
                            unescape(&v[..v.find('"').unwrap_or(v.len())])
                        })
                    }
                    ("a", true) => marks.link = None,
                    ("br", _) => {
                        let kind = current.as_ref().map_or(BlockKind::Paragraph, |b| b.kind);
                        flush(&mut current, &mut blocks);
                        current = Some(Block {
                            kind,
                            spans: Vec::new(),
                        });
                    }
                    _ => {}
                }
                if let Some(kind) = block {
                    flush(&mut current, &mut blocks);
                    if !closing {
                        current = Some(Block {
                            kind,
                            spans: Vec::new(),
                        });
                    }
                }
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                let text = unescape(&rest[..end]);
                rest = &rest[end..];
                if !text.trim().is_empty() || current.is_some() {
                    current.get_or_insert_with(Block::default).spans.push(Span {
                        text,
                        marks: marks.clone(),
                    });
                }
            }
        }
        flush(&mut current, &mut blocks);
        Editor::new(blocks)
    }
}

/// Blocks' HTML (from `Block::to_html`) in one document, list items in
/// their `ul` or `ol`.
pub fn join_html<'a>(blocks: impl Iterator<Item = (BlockKind, &'a str)>) -> String {
    let mut out = String::new();
    let mut list: Option<BlockKind> = None;
    let tag = |l: BlockKind, open: bool| match (l == BlockKind::Bullet, open) {
        (true, true) => "<ul>",
        (true, false) => "</ul>",
        (false, true) => "<ol>",
        (false, false) => "</ol>",
    };
    for (kind, html) in blocks {
        let in_list = matches!(kind, BlockKind::Bullet | BlockKind::Ordered).then_some(kind);
        if list != in_list {
            if let Some(l) = list {
                out.push_str(tag(l, false));
            }
            if let Some(l) = in_list {
                out.push_str(tag(l, true));
            }
            list = in_list;
        }
        out.push_str(html);
    }
    if let Some(l) = list {
        out.push_str(tag(l, false));
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(e: &mut Editor, text: &str) {
        for c in text.chars() {
            e.insert_text(&c.to_string());
        }
    }

    #[test]
    fn typing_enter_and_backspace_edit_the_blocks() {
        let mut e = Editor::default();
        typed(&mut e, "Hello");
        e.enter();
        typed(&mut e, "world");
        assert_eq!(e.text(), "Hello\nworld");
        assert_eq!(e.selection.focus, Pos::new(1, 5));
        e.select(Pos::new(1, 0), Pos::new(1, 0));
        e.delete_backward();
        assert_eq!(e.text(), "Helloworld");
        assert_eq!(e.selection.focus, Pos::new(0, 5));
        e.delete_forward();
        assert_eq!(e.text(), "Helloorld");
    }

    #[test]
    fn a_character_of_several_bytes_is_one_step() {
        let mut e = Editor::from_text("aé€");
        e.select(Pos::new(0, 6), Pos::new(0, 6));
        e.delete_backward();
        assert_eq!(e.text(), "aé");
        e.move_horizontal(false, false);
        assert_eq!(e.selection.focus, Pos::new(0, 1));
    }

    #[test]
    fn bold_on_a_selection_and_off_again() {
        let mut e = Editor::from_text("one two three");
        e.select(Pos::new(0, 4), Pos::new(0, 7));
        e.toggle_mark(Mark::Bold);
        assert_eq!(e.to_html(), "<p>one <strong>two</strong> three</p>");
        assert!(e.has_mark(Mark::Bold));
        e.select(Pos::new(0, 0), Pos::new(0, 13));
        e.toggle_mark(Mark::Bold);
        assert_eq!(e.to_html(), "<p><strong>one two three</strong></p>");
        e.toggle_mark(Mark::Bold);
        assert_eq!(e.to_html(), "<p>one two three</p>");
        assert_eq!(e.blocks[0].spans.len(), 1, "spans merge back");
    }

    #[test]
    fn marks_across_blocks_and_typing_inside_a_mark() {
        let mut e = Editor::from_text("ab\ncd");
        e.select(Pos::new(0, 1), Pos::new(1, 1));
        e.toggle_mark(Mark::Italic);
        e.toggle_mark(Mark::Underline);
        assert_eq!(
            e.to_html(),
            "<p>a<em><u>b</u></em></p><p><em><u>c</u></em>d</p>"
        );
        e.select(Pos::new(0, 2), Pos::new(0, 2));
        typed(&mut e, "X");
        assert_eq!(
            e.to_html(),
            "<p>a<em><u>bX</u></em></p><p><em><u>c</u></em>d</p>"
        );
    }

    #[test]
    fn a_mark_toggled_with_nothing_selected_is_for_what_comes_next() {
        let mut e = Editor::default();
        typed(&mut e, "a");
        e.toggle_mark(Mark::Bold);
        typed(&mut e, "b");
        e.toggle_mark(Mark::Bold);
        typed(&mut e, "c");
        assert_eq!(e.to_html(), "<p>a<strong>b</strong>c</p>");
    }

    #[test]
    fn lists_go_on_with_enter_and_end_on_an_empty_item() {
        let mut e = Editor::default();
        e.set_block(BlockKind::Bullet);
        typed(&mut e, "one");
        e.enter();
        typed(&mut e, "two");
        e.enter();
        e.enter();
        typed(&mut e, "after");
        assert_eq!(e.to_html(), "<ul><li>one</li><li>two</li></ul><p>after</p>");
        e.select(Pos::new(0, 0), Pos::new(1, 0));
        e.set_block(BlockKind::Ordered);
        assert_eq!(e.to_html(), "<ol><li>one</li><li>two</li></ol><p>after</p>");
        e.set_block(BlockKind::Ordered);
        assert_eq!(e.blocks[0].kind, BlockKind::Paragraph);
    }

    #[test]
    fn backspace_at_the_start_of_a_quote_makes_it_a_paragraph_first() {
        let mut e = Editor::from_text("a\nb");
        e.select(Pos::new(1, 0), Pos::new(1, 0));
        e.set_block(BlockKind::Quote);
        assert_eq!(e.to_html(), "<p>a</p><blockquote>b</blockquote>");
        e.delete_backward();
        assert_eq!(e.to_html(), "<p>a</p><p>b</p>");
        e.delete_backward();
        assert_eq!(e.to_html(), "<p>ab</p>");
    }

    #[test]
    fn a_heading_is_followed_by_a_paragraph() {
        let mut e = Editor::default();
        e.set_block(BlockKind::Heading(1));
        typed(&mut e, "Title");
        e.enter();
        typed(&mut e, "body");
        assert_eq!(e.to_html(), "<h1>Title</h1><p>body</p>");
    }

    #[test]
    fn links_are_set_and_removed_on_a_selection() {
        let mut e = Editor::from_text("see the docs");
        e.select(Pos::new(0, 8), Pos::new(0, 12));
        e.set_link(Some("https://rustx.dev/docs?a=1&b=2"));
        assert_eq!(
            e.to_html(),
            "<p>see the <a href=\"https://rustx.dev/docs?a=1&amp;b=2\">docs</a></p>"
        );
        let back = Editor::from_html(&e.to_html());
        assert_eq!(back.blocks, e.blocks);
        e.set_link(None);
        assert_eq!(e.to_html(), "<p>see the docs</p>");
    }

    #[test]
    fn typing_is_undone_by_runs_and_redone() {
        let mut e = Editor::default();
        typed(&mut e, "hello");
        e.enter();
        typed(&mut e, "world");
        e.select(Pos::new(0, 0), Pos::new(0, 5));
        e.toggle_mark(Mark::Bold);
        assert!(e.undo());
        assert_eq!(e.to_html(), "<p>hello</p><p>world</p>");
        assert!(e.undo());
        assert_eq!(e.text(), "hello\n");
        assert!(e.undo());
        assert_eq!(e.text(), "hello");
        assert!(e.undo());
        assert_eq!(e.text(), "");
        assert!(!e.undo());
        assert!(e.redo());
        assert!(e.redo());
        assert_eq!(e.text(), "hello\n");
        typed(&mut e, "x");
        assert!(!e.redo(), "a new edit drops what was undone");
    }

    #[test]
    fn pasting_lines_makes_blocks_and_replaces_the_selection() {
        let mut e = Editor::from_text("start end");
        e.select(Pos::new(0, 6), Pos::new(0, 9));
        e.insert_text("one\r\ntwo\nthree");
        assert_eq!(e.text(), "start one\ntwo\nthree");
        assert_eq!(e.selection.focus, Pos::new(2, 5));
        e.select_all();
        e.insert_text("x");
        assert_eq!(e.text(), "x");
        assert_eq!(e.blocks.len(), 1);
    }

    #[test]
    fn an_input_method_inserts_the_composed_character_once() {
        let mut e = Editor::from_text("caf");
        e.select(Pos::new(0, 3), Pos::new(0, 3));
        e.set_preedit("´");
        assert_eq!(e.text(), "caf");
        e.set_preedit("é");
        e.commit("é");
        assert_eq!(e.text(), "café");
        assert_eq!(e.preedit, None);
        assert_eq!(e.selection.focus, Pos::new(0, 5));
    }

    #[test]
    fn html_reads_back_what_it_wrote_and_plain_html_like_it() {
        let html = "<h2>T</h2><ul><li>a <strong>b</strong></li><li><em>c</em></li></ul><ol><li>d</li></ol><blockquote>q</blockquote><pre>x &lt; y</pre><p><u>u</u> <code>k</code></p>";
        let e = Editor::from_html(html);
        assert_eq!(e.to_html(), html);
        let e = Editor::from_html("<div>one<br>two</div><p><b>bold</b> and <i>it</i></p>");
        assert_eq!(
            e.to_html(),
            "<p>one</p><p>two</p><p><strong>bold</strong> and <em>it</em></p>"
        );
    }

    #[test]
    fn the_selection_is_copied_as_lines_and_cut() {
        let mut e = Editor::from_text("abc\ndef");
        e.select(Pos::new(0, 1), Pos::new(1, 2));
        assert_eq!(e.selected_text(), "bc\nde");
        e.delete_selected();
        assert_eq!(e.text(), "af");
    }

    #[test]
    fn arrows_move_and_extend_across_blocks() {
        let mut e = Editor::from_text("ab\ncd");
        e.select(Pos::new(0, 2), Pos::new(0, 2));
        e.move_horizontal(true, true);
        assert_eq!(
            e.selection,
            Selection {
                anchor: Pos::new(0, 2),
                focus: Pos::new(1, 0)
            }
        );
        e.move_horizontal(true, false);
        assert_eq!(e.selection, Selection::caret(Pos::new(1, 0)));
        e.move_horizontal(false, false);
        assert_eq!(e.selection.focus, Pos::new(0, 2));
    }

    #[test]
    fn ten_thousand_paragraphs_take_a_key_quickly() {
        let mut e = Editor::from_text(
            &vec!["a paragraph of some length, with words in it"; 10_000].join("\n"),
        );
        e.select(Pos::new(5000, 10), Pos::new(5000, 10));
        let started = Instant::now();
        for _ in 0..100 {
            e.insert_text("x");
        }
        let per_key = started.elapsed() / 100;
        assert_eq!(e.blocks[5000].len(), 44 + 100);
        // One undo step for the run: no copy of the document per key.
        assert!(per_key < Duration::from_millis(2), "{per_key:?} a key");
    }

    #[test]
    fn a_thousand_edits_of_a_large_document_keep_a_small_history() {
        let line = "a paragraph of some length, with words in it".repeat(10);
        let mut e = Editor::from_text(&vec![line.as_str(); 2_000].join("\n"));
        let doc = e.text().len();
        for i in 0..1_000 {
            let at = Pos::new(i * 2 % 2_000, 3);
            e.select(at, at);
            e.insert_text("x");
        }
        assert!(e.can_undo());
        let held = e.undo_bytes();
        assert!(held < doc, "{held} bytes of undo for a {doc}-byte document");
    }

    #[test]
    fn every_kind_of_change_is_undone_and_redone_exactly() {
        let mut e = Editor::from_text("one\ntwo\nthree\nfour\nfive");
        let first = e.blocks.clone();
        let steps: [fn(&mut Editor); 6] = [
            |e| e.insert_text("x"),
            |e| e.insert_text("a\nb\nc"),
            |e| e.enter(),
            |e| e.delete_backward(),
            |e| e.delete_forward(),
            |e| e.set_block(BlockKind::Bullet),
        ];
        for i in 0..60 {
            let n = e.blocks.len();
            let (b, c) = (i * 7 % n, (i * 3 + 1) % n);
            let (lo, hi) = (b.min(c), b.max(c));
            let to = e.blocks[hi].len().min(1);
            if i % 5 == 0 {
                e.select(Pos::new(lo, 0), Pos::new(hi, to));
            } else {
                e.select(Pos::new(lo, 0), Pos::new(lo, 0));
            }
            steps[i % steps.len()](&mut e);
        }
        let last = e.blocks.clone();
        while e.undo() {}
        assert_eq!(e.blocks, first);
        while e.redo() {}
        assert_eq!(e.blocks, last);
    }

    /// A view lays out only the blocks between those `take_touched` says
    /// no change reached: a join reaches the block before the caret's.
    #[test]
    fn a_change_says_which_blocks_it_may_have_reached() {
        let mut e = Editor::from_text("a\nb\nc\nd\ne");
        assert_eq!(e.take_touched(), Some((0, 0)));
        assert_eq!(e.take_touched(), None);
        e.select(Pos::new(2, 1), Pos::new(2, 1));
        e.insert_text("x");
        assert_eq!(e.take_touched(), Some((1, 1)));
        e.select(Pos::new(3, 0), Pos::new(3, 0));
        e.delete_backward();
        assert_eq!(e.blocks[2].text(), "cxd");
        assert_eq!(e.take_touched(), Some((2, 0)));
        e.select(Pos::new(1, 0), Pos::new(1, 0));
        e.enter();
        e.select(Pos::new(4, 0), Pos::new(4, 0));
        e.insert_text("y");
        // Two changes: what neither reached.
        assert_eq!(e.take_touched(), Some((0, 0)));
        e.undo();
        assert_eq!(e.take_touched(), Some((0, 0)));
    }
}

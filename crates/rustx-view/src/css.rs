//! Style sheets without a CSS engine: rules read once into selectors and
//! declaration text, matched against the tree with its interaction state.
//!
//! Selectors: type, `#id`, `.class`, `*`, attributes (`[a]`, `=`, `~=`,
//! `|=`, `^=`, `$=`, `*=`, with an `i` flag), the four combinators (` `,
//! `>`, `+`, `~`), lists, `:is()`, `:where()`, `:not()` with lists,
//! `:hover`, `:focus`, `:focus-visible`, `:focus-within`, `:active`,
//! `:checked`, `:disabled`, `:enabled`, `:required`, `:placeholder-shown`,
//! `:empty`, `:root`, `:first-child`, `:last-child`, `:only-child`,
//! `:first-of-type`, `:last-of-type`, `:nth-child()`, `:nth-last-child()`,
//! `:nth-of-type()` (`odd`, `even`, `An+B`). At-rules: `@media` (lists,
//! `and`, `not`, ranges as Tailwind 4 writes them: `(width >= 40rem)`),
//! `@layer`, `@supports`, `@container` (against the window), `@property`
//! (its initial value). `!important` declarations win over the rest.
//! Pseudo-elements and `@keyframes` are skipped.
//!
//! shortcut: sheets are read when the window opens, not compiled at build
//! time; the plan's task 3 moves this parse into `#[rustx::main]`.

use std::collections::HashMap;

use crate::tree::{Id, Tree};

#[derive(Clone, Debug, PartialEq)]
enum AttrOp {
    Exists,
    Equals,
    Word,
    Dash,
    Prefix,
    Suffix,
    Contains,
}

#[derive(Clone, Debug, PartialEq)]
enum Simple {
    Tag(String),
    Id(String),
    Class(String),
    Attr {
        name: String,
        op: AttrOp,
        value: String,
        fold: bool,
    },
    Hover,
    Focus,
    /// Focus the keyboard gave, or a text field's.
    FocusVisible,
    FocusWithin,
    Active,
    Checked,
    Disabled,
    Enabled,
    Required,
    PlaceholderShown,
    Empty,
    Root,
    /// `an+b` among siblings; of the same type; counted from the end.
    Nth {
        a: i32,
        b: i32,
        of_type: bool,
        from_end: bool,
    },
    OnlyChild,
    Is(Vec<Selector>),
    Not(Vec<Selector>),
    /// Something this reader does not know: the selector never matches.
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Combinator {
    Descendant,
    Child,
    Adjacent,
    Sibling,
}

/// Compounds right to left: the subject first, then what is before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    parts: Vec<(Vec<Simple>, Combinator)>,
    pub specificity: (u16, u16, u16),
    /// Matches differently on hover, focus or press: a pointer move must
    /// restyle when any rule has one.
    pub stateful: bool,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub selector: Selector,
    pub declarations: String,
    /// The `!important` ones, applied after everything else.
    pub important: String,
    pub media: Option<Media>,
    pub order: usize,
}

/// One `@media` query list: any of its queries applies.
#[derive(Clone, Debug, Default)]
pub struct Media {
    queries: Vec<Query>,
}

#[derive(Clone, Debug, Default)]
struct Query {
    min_width: Option<f32>,
    max_width: Option<f32>,
    dark: Option<bool>,
    never: bool,
    negated: bool,
}

fn length_px(v: &str) -> Option<f32> {
    let v = v.trim();
    v.strip_suffix("px")
        .and_then(|n| n.trim().parse::<f32>().ok())
        .or_else(|| {
            v.strip_suffix("rem")
                .or_else(|| v.strip_suffix("em"))
                .and_then(|n| n.trim().parse::<f32>().ok())
                .map(|n| n * 16.0)
        })
        .or_else(|| v.parse::<f32>().ok())
}

impl Query {
    fn parse(text: &str) -> Self {
        let mut q = Query::default();
        let mut text = text.trim();
        if let Some(rest) = text.strip_prefix("not ") {
            q.negated = true;
            text = rest;
        }
        let text = text.trim_start_matches("only ");
        for part in text.split(" and ") {
            let p = part.trim();
            if matches!(p, "screen" | "all" | "") {
                continue;
            }
            if p == "print" || p == "speech" {
                q.never = true;
                continue;
            }
            let p = p.trim_start_matches('(').trim_end_matches(')').trim();
            // Ranges: `width >= 40rem`, `width < 600px`, `400px <= width`.
            let ops = [">=", "<=", ">", "<"];
            if let Some(op) = ops.iter().find(|o| p.contains(*o)) {
                let (l, r) = p.split_once(op).unwrap_or(("", ""));
                let (l, r) = (l.trim(), r.trim());
                let (value, op) = if l == "width" {
                    (length_px(r), *op)
                } else if r == "width" {
                    // `400px <= width` is `width >= 400px`.
                    let flipped = match *op {
                        ">=" => "<=",
                        "<=" => ">=",
                        ">" => "<",
                        _ => ">",
                    };
                    (length_px(l), flipped)
                } else {
                    q.never = true;
                    continue;
                };
                match (op, value) {
                    (">=", Some(v)) => q.min_width = Some(v),
                    (">", Some(v)) => q.min_width = Some(v + 0.01),
                    ("<=", Some(v)) => q.max_width = Some(v),
                    ("<", Some(v)) => q.max_width = Some(v - 0.01),
                    _ => q.never = true,
                }
                continue;
            }
            let Some((name, value)) = p.split_once(':') else {
                continue;
            };
            let v = value.trim();
            match name.trim() {
                "min-width" => q.min_width = length_px(v),
                "max-width" => q.max_width = length_px(v),
                "prefers-color-scheme" => q.dark = Some(v == "dark"),
                "hover" | "pointer" | "any-hover" | "any-pointer" => {
                    q.never = v == "none" || v == "coarse"
                }
                "prefers-reduced-motion" => q.never = v == "reduce",
                "orientation" => {}
                _ => q.never = true,
            }
        }
        q
    }

    fn applies(&self, width: f32, dark: bool) -> bool {
        let yes = !self.never
            && self.min_width.is_none_or(|w| width >= w)
            && self.max_width.is_none_or(|w| width <= w)
            && self.dark.is_none_or(|d| d == dark);
        yes != self.negated
    }
}

impl Media {
    fn parse(text: &str) -> Self {
        Media {
            queries: split_top(text, ',').into_iter().map(Query::parse).collect(),
        }
    }

    /// Inside another `@media`: both must apply.
    fn and(&self, outer: Option<&Media>) -> Media {
        match outer {
            None => self.clone(),
            Some(o) => {
                let mut queries = Vec::new();
                for a in &o.queries {
                    for b in &self.queries {
                        // Two queries at once: the tighter bound of each.
                        let mut q = b.clone();
                        q.min_width = match (a.min_width, b.min_width) {
                            (Some(x), Some(y)) => Some(x.max(y)),
                            (x, y) => x.or(y),
                        };
                        q.max_width = match (a.max_width, b.max_width) {
                            (Some(x), Some(y)) => Some(x.min(y)),
                            (x, y) => x.or(y),
                        };
                        q.dark = b.dark.or(a.dark);
                        q.never |= a.never;
                        queries.push(q);
                    }
                }
                Media { queries }
            }
        }
    }

    pub fn applies(&self, width: f32, dark: bool) -> bool {
        self.queries.iter().any(|q| q.applies(width, dark))
    }
}

/// What the pointer and keyboard are on, for `:hover`, `:focus`, `:active`.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub hover: Vec<Id>,
    pub focus: Option<Id>,
    /// The keyboard moved the focus (Tab), not the pointer.
    pub focus_visible: bool,
    pub active: Vec<Id>,
}

pub struct Sheet {
    pub rules: Vec<Rule>,
    pub stateful: bool,
    /// `@property` initial values: the custom properties every element
    /// starts with.
    pub initial: String,
    /// Rules by what their subject must have, so an element is matched
    /// only against the rules that could apply to it.
    by_id: HashMap<String, Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    by_tag: HashMap<String, Vec<usize>>,
    universal: Vec<usize>,
    /// Which sheet this is, rules and all: a new number at each change, so a
    /// restyle knows that what it matched before may match no more.
    generation: u64,
    /// Some rule has `+` or `~`: a change to an element restyles its siblings.
    pub siblings: bool,
    /// Some rule has `:focus-within`: a focus move restyles every ancestor.
    pub focus_within: bool,
}

/// Sheets made, and changed, in this process.
static GENERATIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Whether `test` holds for a part of the selector, `:is()` and `:not()` included.
fn any_part(s: &Selector, test: &dyn Fn(&Simple, Combinator) -> bool) -> bool {
    s.parts.iter().any(|(compound, joiner)| {
        compound.iter().any(|simple| {
            test(simple, *joiner)
                || matches!(simple, Simple::Is(list) | Simple::Not(list) if list.iter().any(|s| any_part(s, test)))
        })
    })
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find("/*") {
        out.push_str(&rest[..at]);
        rest = rest[at + 2..]
            .find("*/")
            .map_or("", |e| &rest[at + 2 + e + 2..]);
    }
    out.push_str(rest);
    out
}

/// The text up to the brace that closes the one just opened.
fn block(text: &str) -> (&str, &str) {
    let mut depth = 1;
    let mut quote: Option<char> = None;
    for (i, c) in text.char_indices() {
        match (c, quote) {
            ('"' | '\'', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            (_, Some(_)) => {}
            ('{', None) => depth += 1,
            ('}', None) => {
                depth -= 1;
                if depth == 0 {
                    return (&text[..i], &text[i + 1..]);
                }
            }
            _ => {}
        }
    }
    (text, "")
}

/// Declarations split into the normal ones and the `!important` ones.
fn split_important(body: &str) -> (String, String) {
    let mut normal = String::new();
    let mut important = String::new();
    for decl in split_top(body, ';') {
        let d = decl.trim();
        if d.is_empty() {
            continue;
        }
        if let Some(stripped) = d
            .strip_suffix("!important")
            .or_else(|| d.strip_suffix("! important"))
        {
            important.push_str(stripped.trim());
            important.push(';');
        } else {
            normal.push_str(d);
            normal.push(';');
        }
    }
    (normal, important)
}

impl Sheet {
    pub fn parse(css: &str) -> Self {
        let mut sheet = Sheet {
            rules: Vec::new(),
            stateful: false,
            initial: String::new(),
            by_id: HashMap::new(),
            by_class: HashMap::new(),
            by_tag: HashMap::new(),
            universal: Vec::new(),
            generation: 0,
            siblings: false,
            focus_within: false,
        };
        sheet.add(css);
        sheet
    }

    /// A number that changes whenever the rules do (`add`, a new sheet).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// More rules, after the ones there (later wins at equal specificity).
    pub fn add(&mut self, css: &str) {
        let css = strip_comments(css);
        let from = self.rules.len();
        self.read(&css, None);
        self.stateful = self.rules.iter().any(|r| r.selector.stateful);
        self.generation = GENERATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        self.siblings = self.rules.iter().any(|r| {
            any_part(&r.selector, &|_, j| {
                matches!(j, Combinator::Adjacent | Combinator::Sibling)
            })
        });
        self.focus_within = self
            .rules
            .iter()
            .any(|r| any_part(&r.selector, &|s, _| matches!(s, Simple::FocusWithin)));
        for i in from..self.rules.len() {
            let subject = self.rules[i]
                .selector
                .parts
                .first()
                .map(|(c, _)| c.as_slice())
                .unwrap_or(&[]);
            let key = subject.iter().find_map(|s| {
                if let Simple::Id(v) = s {
                    Some((0, v.clone()))
                } else {
                    None
                }
            });
            let key = key.or_else(|| {
                subject.iter().find_map(|s| {
                    if let Simple::Class(v) = s {
                        Some((1, v.clone()))
                    } else {
                        None
                    }
                })
            });
            let key = key.or_else(|| {
                subject.iter().find_map(|s| {
                    if let Simple::Tag(v) = s {
                        Some((2, v.clone()))
                    } else {
                        None
                    }
                })
            });
            match key {
                Some((0, k)) => self.by_id.entry(k).or_default().push(i),
                Some((1, k)) => self.by_class.entry(k).or_default().push(i),
                Some((_, k)) => self.by_tag.entry(k).or_default().push(i),
                None => self.universal.push(i),
            }
        }
    }

    fn read(&mut self, mut css: &str, media: Option<&Media>) {
        loop {
            css = css.trim_start();
            if css.is_empty() {
                return;
            }
            let Some(open) = css.find('{') else { return };
            let head = css[..open].trim();
            // A statement at-rule (`@import x;`) before the next block.
            if head.starts_with('@')
                && let Some(semi) = head.find(';')
            {
                css = &css[semi + 1..];
                continue;
            }
            let (body, rest) = block(&css[open + 1..]);
            css = rest;
            if let Some(at) = head.strip_prefix('@') {
                let (name, prelude) = at.split_once(char::is_whitespace).unwrap_or((at, ""));
                match name {
                    "media" => {
                        let m = Media::parse(prelude).and(media);
                        self.read(body, Some(&m));
                    }
                    "container" => {
                        // Measured against the window: no container sizes here.
                        let query = prelude
                            .trim()
                            .trim_start_matches(|c: char| {
                                c.is_alphanumeric() || c == '-' || c == '_'
                            })
                            .trim();
                        let m = Media::parse(query).and(media);
                        self.read(body, Some(&m));
                    }
                    "layer" | "supports" | "scope" => self.read(body, media),
                    "property" => {
                        let initial = body.split(';').find_map(|d| {
                            d.split_once(':')
                                .filter(|(n, _)| n.trim() == "initial-value")
                                .map(|(_, v)| v.trim().to_string())
                        });
                        if let Some(v) = initial {
                            self.initial.push_str(&format!("{}:{v};", prelude.trim()));
                        }
                    }
                    _ => {}
                }
                continue;
            }
            let (declarations, important) = split_important(body.trim());
            for one in split_top(head, ',') {
                if let Some(selector) = parse_selector(one.trim()) {
                    let order = self.rules.len();
                    self.rules.push(Rule {
                        selector,
                        declarations: declarations.clone(),
                        important: important.clone(),
                        media: media.cloned(),
                        order,
                    });
                }
            }
        }
    }

    /// The declarations that apply to `id`, in cascade order: the normal
    /// ones into `out`, the `!important` ones into `important`.
    #[allow(clippy::too_many_arguments)]
    pub fn matching<'a>(
        &'a self,
        tree: &Tree,
        id: Id,
        state: &State,
        width: f32,
        dark: bool,
        out: &mut Vec<&'a str>,
        important: &mut Vec<&'a str>,
    ) {
        let n = tree.get(id);
        let mut candidates: Vec<usize> = self.universal.clone();
        if let Some(v) = n.attr("id").and_then(|i| self.by_id.get(i)) {
            candidates.extend_from_slice(v);
        }
        for class in n.attr("class").unwrap_or("").split_whitespace() {
            if let Some(v) = self.by_class.get(class) {
                candidates.extend_from_slice(v);
            }
        }
        if let Some(v) = self.by_tag.get(&n.tag) {
            candidates.extend_from_slice(v);
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut hits: Vec<&Rule> = candidates
            .into_iter()
            .map(|i| &self.rules[i])
            .filter(|r| r.media.as_ref().is_none_or(|m| m.applies(width, dark)))
            .filter(|r| matches(&r.selector, tree, id, state))
            .collect();
        hits.sort_by_key(|r| (r.selector.specificity, r.order));
        for r in hits {
            if !r.declarations.is_empty() {
                out.push(&r.declarations);
            }
            if !r.important.is_empty() {
                important.push(&r.important);
            }
        }
    }
}

/// Split at `sep` outside brackets, parentheses and quotes.
pub fn split_top(text: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    let mut quote: Option<char> = None;
    for (i, c) in text.char_indices() {
        match (c, quote) {
            ('"' | '\'', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            (_, Some(_)) => {}
            ('(' | '[', None) => depth += 1,
            (')' | ']', None) => depth -= 1,
            (c, None) if c == sep && depth == 0 => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&text[start..]);
    out
}

fn parse_selector(text: &str) -> Option<Selector> {
    let text = text.trim();
    if text.is_empty() || text.contains("::") || text.starts_with('@') {
        return None;
    }
    // Compounds, each with the combinator before it.
    let mut compounds: Vec<(String, Combinator)> = Vec::new();
    let mut current = String::new();
    let mut pending = Combinator::Descendant;
    let mut depth = 0;
    let mut escaped = false;
    for c in text.chars() {
        if escaped {
            current.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' => {
                escaped = true;
                current.push(c);
            }
            '(' | '[' => {
                depth += 1;
                current.push(c);
            }
            ')' | ']' => {
                depth -= 1;
                current.push(c);
            }
            '>' | '+' | '~' if depth == 0 => {
                if !current.trim().is_empty() {
                    compounds.push((std::mem::take(&mut current), pending));
                }
                pending = match c {
                    '>' => Combinator::Child,
                    '+' => Combinator::Adjacent,
                    _ => Combinator::Sibling,
                };
            }
            c if c.is_whitespace() && depth == 0 => {
                if !current.trim().is_empty() {
                    compounds.push((std::mem::take(&mut current), pending));
                    pending = Combinator::Descendant;
                }
            }
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        compounds.push((current, pending));
    }
    if compounds.is_empty() {
        return None;
    }
    let mut spec = (0u16, 0u16, 0u16);
    let mut stateful = false;
    let mut parts = Vec::new();
    for (compound, joiner) in compounds.iter().rev() {
        parts.push((parse_compound(compound, &mut spec, &mut stateful)?, *joiner));
    }
    Some(Selector {
        parts,
        specificity: spec,
        stateful,
    })
}

/// The end of a name: the next `.`, `#`, `[` or `:` that is not escaped
/// (Tailwind writes `.hover\:bg-x:hover`).
fn name_end(s: &str) -> usize {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '.' | '#' | '[' | ':' if !escaped => return i,
            _ => escaped = false,
        }
    }
    s.len()
}

/// The text in the parentheses that open at the start of `s`, and what follows.
fn parenthesised(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[1..i], &s[i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// `odd`, `even`, `3`, `2n+1`, `-n+3`.
fn nth(arg: &str) -> Option<(i32, i32)> {
    let a = arg
        .split(" of ")
        .next()?
        .replace(' ', "")
        .to_ascii_lowercase();
    match a.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    match a.split_once('n') {
        None => a.parse().ok().map(|b| (0, b)),
        Some((coef, rest)) => {
            let coef = match coef {
                "" | "+" => 1,
                "-" => -1,
                c => c.parse().ok()?,
            };
            let b = if rest.is_empty() {
                0
            } else {
                rest.parse().ok()?
            };
            Some((coef, b))
        }
    }
}

fn selector_list(text: &str, stateful: &mut bool) -> Vec<Selector> {
    split_top(text, ',')
        .into_iter()
        .filter_map(|s| parse_selector(s.trim()))
        .inspect(|s| *stateful |= s.stateful)
        .collect()
}

/// The elements under the root that `selectors` match, in document order,
/// with no hover, focus or press: what a test script asks for.
pub fn query(tree: &Tree, selectors: &str) -> Vec<Id> {
    let list = selector_list(selectors, &mut false);
    let state = State::default();
    tree.descendants(tree.root)
        .into_iter()
        .filter(|&n| !tree.get(n).is_text() && list.iter().any(|s| matches(s, tree, n, &state)))
        .collect()
}

fn parse_compound(
    text: &str,
    spec: &mut (u16, u16, u16),
    stateful: &mut bool,
) -> Option<Vec<Simple>> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    if !rest.starts_with(['.', '#', '[', ':']) {
        let end = name_end(rest);
        let tag = &rest[..end];
        if tag != "*" {
            out.push(Simple::Tag(tag.to_ascii_lowercase()));
            spec.2 += 1;
        }
        rest = &rest[end..];
    }
    while !rest.is_empty() {
        let kind = rest.as_bytes()[0];
        rest = &rest[1..];
        match kind {
            b'.' => {
                let end = name_end(rest);
                out.push(Simple::Class(unescape(&rest[..end])));
                spec.1 += 1;
                rest = &rest[end..];
            }
            b'#' => {
                let end = name_end(rest);
                out.push(Simple::Id(unescape(&rest[..end])));
                spec.0 += 1;
                rest = &rest[end..];
            }
            b'[' => {
                let end = rest.find(']')?;
                out.push(attribute(&rest[..end]));
                spec.1 += 1;
                rest = &rest[end + 1..];
            }
            b':' => {
                let end = rest.find(['(', '.', '#', '[', ':']).unwrap_or(rest.len());
                let name = rest[..end].to_ascii_lowercase();
                let (arg, after) = if rest[end..].starts_with('(') {
                    parenthesised(&rest[end..])?
                } else {
                    ("", &rest[end..])
                };
                rest = after;
                let simple = match name.as_str() {
                    "hover" => Simple::Hover,
                    "focus" => Simple::Focus,
                    "focus-visible" => Simple::FocusVisible,
                    "focus-within" => Simple::FocusWithin,
                    "active" => Simple::Active,
                    "checked" => Simple::Checked,
                    "disabled" => Simple::Disabled,
                    "enabled" => Simple::Enabled,
                    "required" => Simple::Required,
                    "placeholder-shown" => Simple::PlaceholderShown,
                    "empty" => Simple::Empty,
                    "root" => Simple::Root,
                    "first-child" => Simple::Nth {
                        a: 0,
                        b: 1,
                        of_type: false,
                        from_end: false,
                    },
                    "last-child" => Simple::Nth {
                        a: 0,
                        b: 1,
                        of_type: false,
                        from_end: true,
                    },
                    "first-of-type" => Simple::Nth {
                        a: 0,
                        b: 1,
                        of_type: true,
                        from_end: false,
                    },
                    "last-of-type" => Simple::Nth {
                        a: 0,
                        b: 1,
                        of_type: true,
                        from_end: true,
                    },
                    "only-child" => Simple::OnlyChild,
                    "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                        let (a, b) = nth(arg)?;
                        Simple::Nth {
                            a,
                            b,
                            of_type: name.ends_with("of-type"),
                            from_end: name.contains("last"),
                        }
                    }
                    "is" | "matches" | "any" | "where" => {
                        let list = selector_list(arg, stateful);
                        // `:where()` weighs nothing; `:is()` its heaviest argument.
                        if name != "where" {
                            let heaviest =
                                list.iter().map(|s| s.specificity).max().unwrap_or_default();
                            spec.0 += heaviest.0;
                            spec.1 += heaviest.1;
                            spec.2 += heaviest.2;
                        }
                        Simple::Is(list)
                    }
                    "not" => {
                        let list = selector_list(arg, stateful);
                        let heaviest = list.iter().map(|s| s.specificity).max().unwrap_or_default();
                        spec.0 += heaviest.0;
                        spec.1 += heaviest.1;
                        spec.2 += heaviest.2;
                        Simple::Not(list)
                    }
                    // Links are never visited here; `:link` and `:any-link` are every `a[href]`.
                    "link" | "any-link" => Simple::Attr {
                        name: "href".into(),
                        op: AttrOp::Exists,
                        value: String::new(),
                        fold: false,
                    },
                    "visited" | "target" | "indeterminate" | "invalid" | "user-invalid"
                    | "autofill" | "has" => Simple::Never,
                    "valid" | "defined" | "scope" | "read-write" => Simple::Is(Vec::new()),
                    _ => Simple::Never,
                };
                if !matches!(simple, Simple::Is(_) | Simple::Not(_)) {
                    spec.1 += 1;
                }
                *stateful |= matches!(
                    simple,
                    Simple::Hover
                        | Simple::Focus
                        | Simple::FocusVisible
                        | Simple::FocusWithin
                        | Simple::Active
                );
                out.push(simple);
            }
            _ => return None,
        }
    }
    Some(out)
}

fn attribute(inner: &str) -> Simple {
    let ops = [
        ("~=", AttrOp::Word),
        ("|=", AttrOp::Dash),
        ("^=", AttrOp::Prefix),
        ("$=", AttrOp::Suffix),
        ("*=", AttrOp::Contains),
        ("=", AttrOp::Equals),
    ];
    for (token, op) in ops {
        if let Some((n, v)) = inner.split_once(token) {
            let v = v.trim();
            let (v, fold) = match v.strip_suffix(" i").or_else(|| v.strip_suffix(" I")) {
                Some(v) => (v.trim(), true),
                None => (v.strip_suffix(" s").unwrap_or(v).trim(), false),
            };
            return Simple::Attr {
                name: n.trim().to_ascii_lowercase(),
                op,
                value: v.trim_matches(['"', '\'']).to_string(),
                fold,
            };
        }
    }
    Simple::Attr {
        name: inner.trim().to_ascii_lowercase(),
        op: AttrOp::Exists,
        value: String::new(),
        fold: false,
    }
}

/// `\:` and the like, as Tailwind writes class names (`hover\:bg-x`).
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The element siblings of `id`, itself included, in order.
fn element_siblings(tree: &Tree, id: Id) -> Vec<Id> {
    match tree.get(id).parent {
        Some(p) => tree
            .get(p)
            .children
            .iter()
            .copied()
            .filter(|&c| !tree.get(c).is_text())
            .collect(),
        None => vec![id],
    }
}

fn simple_matches(s: &Simple, tree: &Tree, id: Id, state: &State) -> bool {
    let n = tree.get(id);
    match s {
        Simple::Tag(t) => n.tag == *t,
        Simple::Id(i) => n.attr("id") == Some(i.as_str()),
        Simple::Class(c) => n
            .attr("class")
            .is_some_and(|cl| cl.split_whitespace().any(|x| x == c)),
        Simple::Attr {
            name,
            op,
            value,
            fold,
        } => {
            let Some(have) = n.attr(name) else {
                return false;
            };
            let (have, value) = if *fold {
                (have.to_lowercase(), value.to_lowercase())
            } else {
                (have.to_string(), value.clone())
            };
            match op {
                AttrOp::Exists => true,
                AttrOp::Equals => have == value,
                AttrOp::Word => have.split_whitespace().any(|w| w == value),
                AttrOp::Dash => have == value || have.starts_with(&format!("{value}-")),
                AttrOp::Prefix => !value.is_empty() && have.starts_with(&value),
                AttrOp::Suffix => !value.is_empty() && have.ends_with(&value),
                AttrOp::Contains => !value.is_empty() && have.contains(&value),
            }
        }
        Simple::Hover => state.hover.contains(&id),
        Simple::Active => state.active.contains(&id),
        Simple::Focus => state.focus == Some(id),
        Simple::FocusVisible => {
            state.focus == Some(id)
                && (state.focus_visible
                    || matches!(n.tag.as_str(), "input" | "textarea" | "select")
                    || n.attr("contenteditable").is_some())
        }
        Simple::FocusWithin => {
            let mut at = state.focus;
            while let Some(f) = at {
                if f == id {
                    return true;
                }
                at = tree.get(f).parent;
            }
            false
        }
        Simple::Checked => {
            n.attr("checked").is_some() || (n.tag == "option" && n.attr("selected").is_some())
        }
        Simple::Disabled => n.attr("disabled").is_some(),
        Simple::Enabled => {
            matches!(
                n.tag.as_str(),
                "input" | "button" | "select" | "textarea" | "option"
            ) && n.attr("disabled").is_none()
        }
        Simple::Required => n.attr("required").is_some(),
        Simple::PlaceholderShown => {
            n.attr("placeholder").is_some() && n.attr("value").is_none_or(str::is_empty)
        }
        Simple::Empty => n
            .children
            .iter()
            .all(|&c| tree.get(c).is_text() && tree.get(c).text.is_empty()),
        Simple::Root => id == tree.root,
        Simple::OnlyChild => element_siblings(tree, id).len() == 1,
        Simple::Nth {
            a,
            b,
            of_type,
            from_end,
        } => {
            let mut sibs = element_siblings(tree, id);
            if *of_type {
                sibs.retain(|&c| tree.get(c).tag == n.tag);
            }
            if *from_end {
                sibs.reverse();
            }
            let Some(pos) = sibs.iter().position(|&c| c == id) else {
                return false;
            };
            let index = pos as i32 + 1;
            if *a == 0 {
                index == *b
            } else {
                let k = index - b;
                k % a == 0 && k / a >= 0
            }
        }
        Simple::Is(list) => list.iter().any(|sel| matches(sel, tree, id, state)),
        Simple::Not(list) => !list.iter().any(|sel| matches(sel, tree, id, state)),
        Simple::Never => false,
    }
}

fn compound_matches(c: &[Simple], tree: &Tree, id: Id, state: &State) -> bool {
    !tree.get(id).is_text() && c.iter().all(|s| simple_matches(s, tree, id, state))
}

fn previous_element(tree: &Tree, id: Id) -> Option<Id> {
    let sibs = element_siblings(tree, id);
    let at = sibs.iter().position(|&c| c == id)?;
    at.checked_sub(1).map(|i| sibs[i])
}

fn matches(sel: &Selector, tree: &Tree, id: Id, state: &State) -> bool {
    fn from(parts: &[(Vec<Simple>, Combinator)], tree: &Tree, id: Id, state: &State) -> bool {
        let Some(((compound, joiner), rest)) = parts.split_first() else {
            return true;
        };
        if !compound_matches(compound, tree, id, state) {
            return false;
        }
        if rest.is_empty() {
            return true;
        }
        match joiner {
            Combinator::Child => tree
                .get(id)
                .parent
                .is_some_and(|p| from(rest, tree, p, state)),
            Combinator::Descendant => {
                let mut up = tree.get(id).parent;
                while let Some(p) = up {
                    if from(rest, tree, p, state) {
                        return true;
                    }
                    up = tree.get(p).parent;
                }
                false
            }
            Combinator::Adjacent => {
                previous_element(tree, id).is_some_and(|p| from(rest, tree, p, state))
            }
            Combinator::Sibling => {
                let mut at = previous_element(tree, id);
                while let Some(p) = at {
                    if from(rest, tree, p, state) {
                        return true;
                    }
                    at = previous_element(tree, p);
                }
                false
            }
        }
    }
    from(&sel.parts, tree, id, state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tree() -> Tree {
        let mut t = Tree::new(&["app".into()]);
        t.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "nav"]),
            json!(["sa", 2, "class", "side dark"]),
            json!(["el", 3, "a"]),
            json!(["sa", 3, "class", "item hover:bg"]),
            json!(["sa", 3, "href", "/docs/intro"]),
            json!(["el", 4, "a"]),
            json!(["sa", 4, "class", "item"]),
            json!(["el", 5, "a"]),
            json!(["sa", 5, "class", "item"]),
            json!(["ap", 2, 3]),
            json!(["ap", 2, 4]),
            json!(["ap", 2, 5]),
            json!(["ap", 1, 2]),
        ]);
        t
    }

    fn matched(sheet: &Sheet, t: &Tree, id: Id, state: &State, width: f32) -> Vec<String> {
        let (mut out, mut imp) = (Vec::new(), Vec::new());
        sheet.matching(t, id, state, width, false, &mut out, &mut imp);
        out.into_iter().chain(imp).map(str::to_string).collect()
    }

    #[test]
    fn selectors_match_by_class_descent_and_state() {
        let t = tree();
        let a = t.of_runtime(3).unwrap();
        let sheet = Sheet::parse(
            "/* c */ .side .item { color: red } nav > a { gap: 1px } .x .item { top: 0 }
             @media (min-width: 600px) { .item { left: 1px } }
             .item:hover { color: blue } .hover\\:bg:hover { background: #000 } a::before { x: y }",
        );
        assert_eq!(
            matched(&sheet, &t, a, &State::default(), 800.0),
            ["gap: 1px;", "left: 1px;", "color: red;"]
        );
        let hovered = State {
            hover: vec![a],
            ..Default::default()
        };
        assert_eq!(
            matched(&sheet, &t, a, &hovered, 500.0),
            [
                "gap: 1px;",
                "color: red;",
                "color: blue;",
                "background: #000;"
            ]
        );
        assert!(sheet.stateful);
    }

    #[test]
    fn siblings_positions_and_lists_match() {
        let t = tree();
        let (a, b, c) = (
            t.of_runtime(3).unwrap(),
            t.of_runtime(4).unwrap(),
            t.of_runtime(5).unwrap(),
        );
        let sheet = Sheet::parse(
            ".item + .item { k: adjacent } .item ~ a { k: sibling } a:nth-child(2n+1) { k: odd } a:last-child { k: last }
             :is(nav, ul) > a:first-of-type { k: first } a:not(.item, .x) { k: never } a[href^='/docs' i] { k: prefix }
             a:where(.item) { k: weightless } .item { color: red !important } .side .item { color: blue }",
        );
        let none = State::default();
        assert_eq!(
            matched(&sheet, &t, a, &none, 800.0),
            [
                "k: weightless;",
                "k: odd;",
                "k: prefix;",
                "k: first;",
                "color: blue;",
                "color: red;"
            ]
        );
        assert_eq!(
            matched(&sheet, &t, b, &none, 800.0),
            [
                "k: weightless;",
                "k: sibling;",
                "k: adjacent;",
                "color: blue;",
                "color: red;"
            ]
        );
        assert!(matched(&sheet, &t, c, &none, 800.0).contains(&"k: last;".to_string()));
    }

    #[test]
    fn media_ranges_lists_and_properties_read() {
        let t = tree();
        let a = t.of_runtime(3).unwrap();
        let sheet = Sheet::parse(
            "@media (width >= 40rem) { a { k: wide } } @media print, (max-width: 300px) { a { k: narrow } }
             @media not print { a { k: screen } } @property --tw-shadow { syntax: '*'; inherits: false; initial-value: 0 0 #0000 }
             @media (min-width: 100px) { @media (max-width: 200px) { a { k: both } } }",
        );
        assert_eq!(
            matched(&sheet, &t, a, &State::default(), 700.0),
            ["k: wide;", "k: screen;"]
        );
        assert_eq!(
            matched(&sheet, &t, a, &State::default(), 150.0),
            ["k: narrow;", "k: screen;", "k: both;"]
        );
        assert_eq!(sheet.initial, "--tw-shadow:0 0 #0000;");
    }

    #[test]
    fn nth_reads_its_forms() {
        assert_eq!(nth("odd"), Some((2, 1)));
        assert_eq!(nth("-n+3"), Some((-1, 3)));
        assert_eq!(nth("4"), Some((0, 4)));
        assert_eq!(nth("3n"), Some((3, 0)));
    }
}

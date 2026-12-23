//! Style sheets without a CSS engine: rules read once into selectors and
//! declaration text, matched against the tree with its interaction state.
//!
//! What is read: type, `#id`, `.class`, `[attr]`, `[attr=value]`, `*`,
//! descendant and child combinators, selector lists, `:hover`, `:focus`,
//! `:focus-visible`, `:focus-within`, `:active`, `:checked`, `:disabled`,
//! `:first-child`, `:last-child`, `:not(simple)`, `:root`, `@media` with
//! `min-width`, `max-width` and `prefers-color-scheme`, `@layer` blocks
//! (flattened, in order). Pseudo-elements and `@keyframes` are skipped.
//!
//! shortcut: sheets are read when the window opens, not compiled at build
//! time; the plan's task 3 moves this parse into `#[rustx::main]`.

use std::collections::HashMap;

use crate::tree::{Id, Tree};

#[derive(Clone, Debug, PartialEq)]
enum Simple {
    Tag(String),
    Id(String),
    Class(String),
    Attr(String, Option<String>),
    Hover,
    Focus,
    FocusWithin,
    Active,
    Checked,
    Disabled,
    FirstChild,
    LastChild,
    Root,
    Not(Box<Simple>),
    /// Something this reader does not know: the selector never matches.
    Never,
}

#[derive(Clone, Debug, PartialEq)]
enum Combinator {
    Descendant,
    Child,
}

/// Compounds right to left: the subject first, then what is above it.
#[derive(Clone, Debug)]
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
    pub media: Option<Media>,
    pub order: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Media {
    min_width: Option<f32>,
    max_width: Option<f32>,
    dark: Option<bool>,
    never: bool,
}

impl Media {
    fn parse(text: &str) -> Self {
        let mut m = Media::default();
        for part in text.split("and") {
            let p = part.trim().trim_start_matches("screen").trim().trim_start_matches('(').trim_end_matches(')');
            let Some((name, value)) = p.split_once(':') else {
                if p == "print" {
                    m.never = true;
                }
                continue;
            };
            let v = value.trim();
            let px = v.trim_end_matches("px").parse::<f32>().ok().or_else(|| v.strip_suffix("rem").and_then(|n| n.parse::<f32>().ok()).map(|n| n * 16.0));
            match name.trim() {
                "min-width" => m.min_width = px,
                "max-width" => m.max_width = px,
                "prefers-color-scheme" => m.dark = Some(v == "dark"),
                "hover" | "pointer" | "any-hover" => {}
                _ => m.never = true,
            }
        }
        m
    }

    pub fn applies(&self, width: f32, dark: bool) -> bool {
        !self.never
            && self.min_width.is_none_or(|w| width >= w)
            && self.max_width.is_none_or(|w| width <= w)
            && self.dark.is_none_or(|d| d == dark)
    }
}

/// What the pointer and keyboard are on, for `:hover`, `:focus`, `:active`.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub hover: Vec<Id>,
    pub focus: Option<Id>,
    pub active: Vec<Id>,
}

pub struct Sheet {
    pub rules: Vec<Rule>,
    pub stateful: bool,
    /// Rules by what their subject must have, so an element is matched
    /// only against the rules that could apply to it.
    by_id: HashMap<String, Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    by_tag: HashMap<String, Vec<usize>>,
    universal: Vec<usize>,
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find("/*") {
        out.push_str(&rest[..at]);
        rest = rest[at + 2..].find("*/").map_or("", |e| &rest[at + 2 + e + 2..]);
    }
    out.push_str(rest);
    out
}

/// The text up to the brace that closes the one just opened.
fn block(text: &str) -> (&str, &str) {
    let mut depth = 1;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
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

impl Sheet {
    pub fn parse(css: &str) -> Self {
        let mut sheet = Sheet { rules: Vec::new(), stateful: false, by_id: HashMap::new(), by_class: HashMap::new(), by_tag: HashMap::new(), universal: Vec::new() };
        sheet.add(css);
        sheet
    }

    /// More rules, after the ones there (later wins at equal specificity).
    pub fn add(&mut self, css: &str) {
        let css = strip_comments(css);
        let from = self.rules.len();
        self.read(&css, None);
        self.stateful = self.rules.iter().any(|r| r.selector.stateful);
        for i in from..self.rules.len() {
            let subject = self.rules[i].selector.parts.first().map(|(c, _)| c.as_slice()).unwrap_or(&[]);
            let key = subject.iter().find_map(|s| match s {
                Simple::Id(v) => Some((0, v.clone())),
                _ => None,
            });
            let key = key.or_else(|| subject.iter().find_map(|s| if let Simple::Class(v) = s { Some((1, v.clone())) } else { None }));
            let key = key.or_else(|| subject.iter().find_map(|s| if let Simple::Tag(v) = s { Some((2, v.clone())) } else { None }));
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
            if let Some(semi) = head.find(';')
                && head.starts_with('@')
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
                        let m = Media::parse(prelude);
                        self.read(body, Some(&m));
                    }
                    "layer" | "supports" | "container" => self.read(body, media),
                    _ => {}
                }
                continue;
            }
            let declarations = body.trim().to_string();
            for one in split_top(head, ',') {
                if let Some(selector) = parse_selector(one.trim()) {
                    let order = self.rules.len();
                    self.rules.push(Rule { selector, declarations: declarations.clone(), media: media.cloned(), order });
                }
            }
        }
    }

    /// The declarations that apply to `id`, in cascade order.
    pub fn matching<'a>(&'a self, tree: &Tree, id: Id, state: &State, width: f32, dark: bool, out: &mut Vec<&'a str>) {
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
        out.extend(hits.into_iter().map(|r| r.declarations.as_str()));
    }
}

/// Split at `sep` outside brackets and parentheses.
fn split_top(text: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if c == sep && depth == 0 => {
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
    if text.is_empty() || text.contains("::") {
        return None;
    }
    // Tokens: compounds and combinators.
    let mut compounds: Vec<(String, Combinator)> = Vec::new();
    let mut current = String::new();
    let mut pending = Combinator::Descendant;
    let mut depth = 0;
    for c in text.chars() {
        match c {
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
                    compounds.push((std::mem::take(&mut current), pending.clone()));
                }
                if c != '>' {
                    // Sibling combinators are not read: never matches.
                    return None;
                }
                pending = Combinator::Child;
            }
            c if c.is_whitespace() && depth == 0 => {
                if !current.trim().is_empty() {
                    compounds.push((std::mem::take(&mut current), pending.clone()));
                    pending = Combinator::Descendant;
                }
            }
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        compounds.push((current, pending));
    }
    let mut spec = (0u16, 0u16, 0u16);
    let mut stateful = false;
    let mut parts = Vec::new();
    // Right to left; the combinator stored with a compound is the one that
    // joins it to the compound on its left.
    for (i, (compound, _)) in compounds.iter().enumerate().rev() {
        let simples = parse_compound(compound, &mut spec, &mut stateful)?;
        let joiner = compounds.get(i).map(|(_, c)| c.clone()).unwrap_or(Combinator::Descendant);
        parts.push((simples, joiner));
    }
    Some(Selector { parts, specificity: spec, stateful })
}

fn parse_compound(text: &str, spec: &mut (u16, u16, u16), stateful: &mut bool) -> Option<Vec<Simple>> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    // The end of a name: the next `.`, `#`, `[` or `:` that is not escaped
    // (Tailwind writes `.hover\:bg-x:hover`).
    let name_end = |s: &str| {
        let mut escaped = false;
        for (i, c) in s.char_indices() {
            match c {
                '\\' if !escaped => escaped = true,
                '.' | '#' | '[' | ':' if !escaped => return i,
                _ => escaped = false,
            }
        }
        s.len()
    };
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
                out.push(Simple::Id(rest[..end].to_string()));
                spec.0 += 1;
                rest = &rest[end..];
            }
            b'[' => {
                let end = rest.find(']')?;
                let inner = &rest[..end];
                let simple = match inner.split_once('=') {
                    Some((n, v)) => Simple::Attr(n.trim().to_string(), Some(v.trim().trim_matches(['"', '\'']).to_string())),
                    None => Simple::Attr(inner.trim().to_string(), None),
                };
                out.push(simple);
                spec.1 += 1;
                rest = &rest[end + 1..];
            }
            b':' => {
                let (name, after) = if rest.starts_with("not(") {
                    let close = rest.find(')')?;
                    (&rest[..close + 1], &rest[close + 1..])
                } else {
                    let end = name_end(rest);
                    (&rest[..end], &rest[end..])
                };
                rest = after;
                spec.1 += 1;
                let simple = match name {
                    "hover" => Simple::Hover,
                    "focus" | "focus-visible" => Simple::Focus,
                    "focus-within" => Simple::FocusWithin,
                    "active" => Simple::Active,
                    "checked" => Simple::Checked,
                    "disabled" => Simple::Disabled,
                    "first-child" => Simple::FirstChild,
                    "last-child" => Simple::LastChild,
                    "root" => Simple::Root,
                    n if n.starts_with("not(") => {
                        let inner = &n[4..n.len() - 1];
                        let mut s = (0, 0, 0);
                        let mut inner_state = false;
                        let one = parse_compound(inner, &mut s, &mut inner_state)?;
                        *stateful |= inner_state;
                        Simple::Not(Box::new(one.into_iter().next().unwrap_or(Simple::Never)))
                    }
                    _ => Simple::Never,
                };
                *stateful |= matches!(simple, Simple::Hover | Simple::Focus | Simple::FocusWithin | Simple::Active);
                out.push(simple);
            }
            _ => return None,
        }
    }
    Some(out)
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

fn simple_matches(s: &Simple, tree: &Tree, id: Id, state: &State) -> bool {
    let n = tree.get(id);
    match s {
        Simple::Tag(t) => n.tag == *t,
        Simple::Id(i) => n.attr("id") == Some(i.as_str()),
        Simple::Class(c) => n.attr("class").is_some_and(|cl| cl.split_whitespace().any(|x| x == c)),
        Simple::Attr(a, v) => match (n.attr(a), v) {
            (Some(_), None) => true,
            (Some(have), Some(want)) => have == want,
            _ => false,
        },
        Simple::Hover => state.hover.contains(&id),
        Simple::Active => state.active.contains(&id),
        Simple::Focus => state.focus == Some(id),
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
        Simple::Checked => n.attr("checked").is_some(),
        Simple::Disabled => n.attr("disabled").is_some(),
        Simple::FirstChild => n.parent.is_some_and(|p| tree.get(p).children.iter().find(|&&c| !tree.get(c).is_text()) == Some(&id)),
        Simple::LastChild => n.parent.is_some_and(|p| tree.get(p).children.iter().rev().find(|&&c| !tree.get(c).is_text()) == Some(&id)),
        Simple::Root => id == tree.root,
        Simple::Not(inner) => !simple_matches(inner, tree, id, state),
        Simple::Never => false,
    }
}

fn compound_matches(c: &[Simple], tree: &Tree, id: Id, state: &State) -> bool {
    !tree.get(id).is_text() && c.iter().all(|s| simple_matches(s, tree, id, state))
}

fn matches(sel: &Selector, tree: &Tree, id: Id, state: &State) -> bool {
    fn from(parts: &[(Vec<Simple>, Combinator)], tree: &Tree, id: Id, state: &State) -> bool {
        let Some(((compound, joiner), rest)) = parts.split_first() else { return true };
        if !compound_matches(compound, tree, id, state) {
            return false;
        }
        if rest.is_empty() {
            return true;
        }
        let mut up = tree.get(id).parent;
        match joiner {
            Combinator::Child => up.is_some_and(|p| from(rest, tree, p, state)),
            Combinator::Descendant => {
                while let Some(p) = up {
                    if from(rest, tree, p, state) {
                        return true;
                    }
                    up = tree.get(p).parent;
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
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
        ]);
        t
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
        let mut out = Vec::new();
        sheet.matching(&t, a, &State::default(), 800.0, false, &mut out);
        assert_eq!(out, ["gap: 1px", "left: 1px", "color: red"]);
        let hovered = State { hover: vec![a], ..Default::default() };
        out.clear();
        sheet.matching(&t, a, &hovered, 500.0, false, &mut out);
        assert_eq!(out, ["gap: 1px", "color: red", "color: blue", "background: #000"]);
        assert!(sheet.stateful);
    }
}

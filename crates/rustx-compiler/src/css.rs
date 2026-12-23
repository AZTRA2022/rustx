//! The CSS rustx's own engine (`rustx-view`) draws, checked at build time.
//!
//! `rustx-view` reads style sheets without a CSS engine. What it reads is a
//! subset of CSS; this module knows that subset and names, at build time,
//! each rule outside it with its file and line, so a style that would not
//! show is said once in the build and not found later on screen. The rest
//! of the sheet still applies.
//!
//! The lists below are the subset. `rustx-view`'s tests read this file and
//! check that every property named here is one its style code handles.

/// Properties `rustx-view` turns into layout or paint.
pub const PROPERTIES: &[&str] = &[
    "accent-color",
    "align-content",
    "align-items",
    "align-self",
    "aspect-ratio",
    "backdrop-filter",
    "background",
    "background-color",
    "background-image",
    "border",
    "border-block",
    "border-bottom",
    "border-bottom-color",
    "border-bottom-left-radius",
    "border-bottom-right-radius",
    "border-bottom-width",
    "border-color",
    "border-inline",
    "border-left",
    "border-left-color",
    "border-left-width",
    "border-radius",
    "border-right",
    "border-right-color",
    "border-right-width",
    "border-style",
    "border-top",
    "border-top-color",
    "border-top-left-radius",
    "border-top-right-radius",
    "border-top-width",
    "border-width",
    "bottom",
    "box-shadow",
    "box-sizing",
    "color",
    "column-gap",
    "cursor",
    "display",
    "fill",
    "flex",
    "flex-basis",
    "flex-direction",
    "flex-flow",
    "flex-grow",
    "flex-shrink",
    "flex-wrap",
    "font",
    "font-family",
    "font-size",
    "font-style",
    "font-variant-numeric",
    "font-weight",
    "gap",
    "grid-auto-columns",
    "grid-auto-flow",
    "grid-auto-rows",
    "grid-column",
    "grid-column-end",
    "grid-column-start",
    "grid-gap",
    "grid-row",
    "grid-row-end",
    "grid-row-start",
    "grid-template-columns",
    "grid-template-rows",
    "height",
    "inset",
    "justify-content",
    "justify-items",
    "justify-self",
    "left",
    "letter-spacing",
    "line-height",
    "list-style",
    "list-style-type",
    "margin",
    "margin-block",
    "margin-block-end",
    "margin-block-start",
    "margin-bottom",
    "margin-inline",
    "margin-inline-end",
    "margin-inline-start",
    "margin-left",
    "margin-right",
    "margin-top",
    "max-height",
    "max-width",
    "min-height",
    "min-width",
    "object-fit",
    "opacity",
    "order",
    "outline",
    "outline-offset",
    "overflow",
    "overflow-x",
    "overflow-y",
    "padding",
    "padding-block",
    "padding-block-end",
    "padding-block-start",
    "padding-bottom",
    "padding-inline",
    "padding-inline-end",
    "padding-inline-start",
    "padding-left",
    "padding-right",
    "padding-top",
    "place-content",
    "place-items",
    "place-self",
    "pointer-events",
    "position",
    "right",
    "rotate",
    "row-gap",
    "scale",
    "stroke",
    "text-align",
    "text-decoration",
    "text-decoration-line",
    "text-overflow",
    "text-shadow",
    "text-transform",
    "text-wrap",
    "text-wrap-mode",
    "top",
    "transform",
    "translate",
    "visibility",
    "white-space",
    "width",
    "z-index",
];

/// Properties with nothing to draw in a desktop window, or that only tune
/// what is drawn: accepted without a word, as a browser's defaults write
/// them (Tailwind's preflight is full of them).
const QUIET: &[&str] = &[
    "tab-size",
    "font-feature-settings",
    "font-variation-settings",
    "text-size-adjust",
    "appearance",
    "resize",
    "user-select",
    "border-collapse",
    "border-spacing",
    "text-indent",
    "vertical-align",
    "text-rendering",
    "font-smoothing",
    "content",
    "quotes",
    "touch-action",
    "will-change",
    "speak",
    "print-color-adjust",
    "color-scheme",
    "caret-color",
    "text-underline-offset",
    "text-decoration-color",
    "text-decoration-style",
    "text-decoration-thickness",
    "outline-color",
    "outline-style",
    "outline-width",
    "scroll-behavior",
    "overscroll-behavior",
    "-moz-osx-font-smoothing",
    "hyphens",
    "word-break",
    "overflow-wrap",
    "word-wrap",
    "isolation",
    "contain",
    "background-clip",
    "background-origin",
    "background-position",
    "background-repeat",
    "background-size",
    "list-style-position",
    "list-style-image",
    "font-kerning",
    "font-optical-sizing",
    "font-synthesis",
    "line-break",
    "unicode-bidi",
    "direction",
    "forced-color-adjust",
    "mask",
    "mask-image",
    "border-image",
    "scrollbar-width",
    "scrollbar-color",
    "scrollbar-gutter",
    "backface-visibility",
    "transform-origin",
    "transform-style",
    "perspective",
];

/// Pseudo-classes the selectors match.
const PSEUDO_CLASSES: &[&str] = &[
    "hover",
    "focus",
    "focus-visible",
    "focus-within",
    "active",
    "checked",
    "disabled",
    "enabled",
    "required",
    "placeholder-shown",
    "empty",
    "root",
    "first-child",
    "last-child",
    "only-child",
    "first-of-type",
    "last-of-type",
    "nth-child",
    "nth-last-child",
    "nth-of-type",
    "is",
    "where",
    "not",
];

/// At-rules read; the others are skipped whole.
const AT_RULES: &[&str] = &[
    "media",
    "layer",
    "supports",
    "property",
    "import",
    "charset",
    "namespace",
    "font-face",
];

/// One rule outside the subset.
#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    /// 1-based line in the sheet.
    pub line: usize,
    pub what: String,
}

/// The property a declaration sets, without its vendor prefix.
fn base_property(name: &str) -> &str {
    for p in ["-webkit-", "-moz-", "-ms-", "-o-"] {
        if let Some(rest) = name.strip_prefix(p) {
            return rest;
        }
    }
    name
}

fn line_at(css: &str, at: usize) -> usize {
    css[..at].bytes().filter(|&b| b == b'\n').count() + 1
}

/// `css` with comments blanked, offsets kept.
fn blank_comments(css: &str) -> String {
    let mut out = css.to_string().into_bytes();
    let mut i = 0;
    let b = css.as_bytes();
    while i + 1 < b.len() {
        if b[i] == b'/' && b[i + 1] == b'*' {
            let end = css[i + 2..].find("*/").map_or(b.len(), |e| i + 2 + e + 2);
            for c in &mut out[i..end] {
                if *c != b'\n' {
                    *c = b' ';
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// The pseudo-classes and pseudo-elements a selector names.
fn selector_warnings(selector: &str, declarations: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = selector.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    let mut bracket = 0;
    while i < b.len() {
        let c = b[i];
        match (c, quote) {
            (b'\\', _) => {
                i += 2;
                continue;
            }
            (b'"' | b'\'', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            (_, Some(_)) => {}
            (b'[', None) => bracket += 1,
            (b']', None) => bracket -= 1,
            (b':', None) if bracket == 0 => {
                let element = b.get(i + 1) == Some(&b':');
                let start = if element { i + 2 } else { i + 1 };
                let end = selector[start..]
                    .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
                    .map_or(selector.len(), |e| start + e);
                let name = &selector[start..end];
                if element {
                    // A box of its own (`::before`, `::after` with `content`) is not
                    // drawn; a browser's own parts (`::placeholder`, scroll bars)
                    // just keep their look.
                    if matches!(name, "before" | "after" | "marker")
                        && declarations.contains("content")
                    {
                        out.push(format!("`::{name}` is not drawn"));
                    }
                } else if !name.is_empty()
                    && !PSEUDO_CLASSES.contains(&name)
                    && !name.starts_with("-")
                {
                    out.push(format!("`:{name}` never matches"));
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn walk(text: &str, offset: usize, out: &mut Vec<Warning>) {
    let full = text;
    let mut pos = 0;
    let bytes = full.as_bytes();
    while pos < bytes.len() {
        // The prelude: up to `{` or `;` (a statement at-rule).
        let Some(rel) = full[pos..].find(['{', ';', '}']) else {
            break;
        };
        let stop = pos + rel;
        let prelude = full[pos..stop].trim();
        let prelude_at = pos + (full[pos..stop].len() - full[pos..stop].trim_start().len());
        if bytes[stop] != b'{' {
            pos = stop + 1;
            continue;
        }
        // The matching `}`.
        let mut depth = 0;
        let mut end = stop;
        for (i, c) in full[stop..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = stop + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        if end == stop {
            end = full.len();
        }
        let body_start = stop + 1;
        let body = &full[body_start..end.max(body_start)];
        if let Some(at) = prelude.strip_prefix('@') {
            let name = at
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .next()
                .unwrap_or("");
            let line = line_at_global(full, prelude_at, offset);
            match name {
                "media" => {
                    for w in media_warnings(&at[name.len()..]) {
                        out.push(Warning { line, what: w });
                    }
                    walk(body, offset + body_start, out);
                }
                "layer" | "supports" => walk(body, offset + body_start, out),
                "container" => {
                    out.push(Warning {
                        line,
                        what: "`@container` is measured against the window, not the container"
                            .into(),
                    });
                    walk(body, offset + body_start, out);
                }
                n if AT_RULES.contains(&n) => {}
                "keyframes" | "-webkit-keyframes" => out.push(Warning {
                    line,
                    what: "`@keyframes`: animations are not drawn".into(),
                }),
                other => out.push(Warning {
                    line,
                    what: format!("`@{other}` is skipped"),
                }),
            }
        } else {
            let line = line_at_global(full, prelude_at, offset);
            let mut reasons = selector_warnings(prelude, body);
            // Nested rules (CSS nesting) are read as plain declarations.
            if body.contains('{') {
                reasons.push("nested rules are not read".into());
            }
            for decl in body.split(';') {
                let Some((name, _)) = decl.split_once(':') else {
                    continue;
                };
                let name = name.trim();
                if name.is_empty()
                    || name.starts_with("--")
                    || name.contains('{')
                    || name.contains('&')
                {
                    continue;
                }
                let base = base_property(&name.to_ascii_lowercase()).to_string();
                if !PROPERTIES.contains(&base.as_str())
                    && !QUIET.contains(&base.as_str())
                    && !base.starts_with("transition")
                    && !base.starts_with("animation")
                {
                    reasons.push(format!("`{name}` is not drawn"));
                }
                if base.starts_with("transition") || base.starts_with("animation") {
                    // Applied at once: the end state shows, without the motion.
                    continue;
                }
            }
            reasons.dedup();
            for r in reasons {
                out.push(Warning {
                    line,
                    what: format!("{r} (in `{}`)", short(prelude)),
                });
            }
        }
        pos = end + 1;
    }
}

fn line_at_global(text: &str, at: usize, offset: usize) -> usize {
    // `offset` is where `text` starts in the sheet; lines before it are
    // counted by the caller's text, so walk carries the global count.
    LINES.with(|l| {
        let base = l.borrow();
        base.as_ref().map_or_else(
            || line_at(text, at),
            |(sheet, _)| line_at(sheet, offset + at),
        )
    })
}

thread_local! {
    /// The whole sheet while `check_file` walks it, for global line numbers.
    static LINES: std::cell::RefCell<Option<(String, ())>> = const { std::cell::RefCell::new(None) };
}

/// Media features other than widths and the color scheme.
fn media_warnings(query: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = query;
    while let Some(open) = rest.find('(') {
        let close = rest[open..].find(')').map_or(rest.len(), |c| open + c);
        let feature = rest[open + 1..close].trim();
        let name = feature
            .split([':', '<', '>', '=', ' '])
            .next()
            .unwrap_or("")
            .trim();
        let known = matches!(
            name,
            "min-width"
                | "max-width"
                | "width"
                | "prefers-color-scheme"
                | "hover"
                | "pointer"
                | "prefers-reduced-motion"
                | "orientation"
                | "min-height"
                | "max-height"
                | "height"
        );
        if !known && !name.is_empty() {
            out.push(format!("`@media ({name})` never applies"));
        }
        rest = &rest[(close + 1).min(rest.len())..];
    }
    out
}

fn short(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > 60 {
        format!("{}…", s.chars().take(60).collect::<String>())
    } else {
        s
    }
}

/// Each rule of `css` outside the subset, with its line.
pub fn check_sheet(css: &str) -> Vec<Warning> {
    let text = blank_comments(css);
    LINES.with(|l| *l.borrow_mut() = Some((text.clone(), ())));
    let mut out = Vec::new();
    walk(&text, 0, &mut out);
    LINES.with(|l| *l.borrow_mut() = None);
    out.sort_by_key(|w| w.line);
    out
}

/// The warnings of a file as a build prints them: `warning: file:line: what`.
/// One line per distinct reason; a reason seen again says how many times.
/// `lines_before`: where the sheet starts in its file (a `<style>` in a page).
pub fn report(file: &str, css: &str, lines_before: usize) -> Vec<String> {
    let mut seen: Vec<(String, usize, usize)> = Vec::new();
    for w in check_sheet(css) {
        let key = w.what.split(" (in `").next().unwrap_or(&w.what).to_string();
        match seen.iter_mut().find(|(k, _, _)| *k == key) {
            Some(s) => s.2 += 1,
            None => seen.push((key, w.line + lines_before, 1)),
        }
    }
    seen.into_iter()
        .map(|(what, line, n)| {
            let more = if n > 1 {
                format!(" ({} more)", n - 1)
            } else {
                String::new()
            };
            format!("warning: {file}:{line}: {what}{more}; rustx-view draws the rest of the sheet")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whats(css: &str) -> Vec<(usize, String)> {
        check_sheet(css)
            .into_iter()
            .map(|w| (w.line, w.what))
            .collect()
    }

    #[test]
    fn tailwind_rules_inside_the_subset_say_nothing() {
        let css = ".flex{display:flex}\n.p-4{padding:calc(var(--spacing)*4)}\n.rounded-lg{border-radius:var(--radius-lg)}\n\
            .shadow{--tw-shadow:0 1px 3px #0001;box-shadow:var(--tw-shadow)}\n.text-sm{font-size:.875rem;line-height:1.4}\n\
            .opacity-50{opacity:.5}\n.rotate-45{rotate:45deg}\n.transition{transition-property:color;transition-duration:.15s}\n\
            .hover\\:bg-sky-700:hover{background-color:#0369a1}\n.focus\\:ring:focus-visible{outline:2px solid}\n\
            .disabled\\:opacity-50:disabled{opacity:.5}\n.group:hover .group-hover\\:underline{text-decoration-line:underline}\n\
            .dark\\:bg-black:where(.dark,.dark *){background:#000}\n\
            @media (width>=48rem){.md\\:grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}}\n\
            @media (prefers-color-scheme:dark){.x{color:white}}\n@layer base{*,::before,::after{box-sizing:border-box;border:0 solid}}\n\
            @property --tw-shadow{syntax:\"*\";inherits:false}";
        assert_eq!(whats(css), []);
    }

    #[test]
    fn a_rule_outside_the_subset_is_named_with_its_line() {
        let css = ".a{color:red}\n.b:has(.c){color:blue}\n\n@container (min-width:10rem){.d{display:none}}\n.e{clip-path:circle()}";
        let w = whats(css);
        assert_eq!(w.len(), 3, "{w:?}");
        assert_eq!(w[0].0, 2);
        assert!(w[0].1.contains(":has"));
        assert_eq!(w[1].0, 4);
        assert!(w[1].1.contains("@container"));
        assert_eq!(w[2].0, 5);
        assert!(w[2].1.contains("clip-path"));
    }

    #[test]
    fn comments_and_nesting_keep_their_lines() {
        let css = "/* one\n two */\n@media (min-width:1px){\n  .a{filter:blur(2px)}\n}";
        assert_eq!(
            whats(css),
            [(4, "`filter` is not drawn (in `.a`)".to_string())]
        );
    }

    #[test]
    fn generated_boxes_and_animations_warn() {
        let w = whats(
            ".a::before{content:\"x\"}\n.b::placeholder{color:gray}\n@keyframes spin{to{rotate:1turn}}\n@media print{.c{color:red}}\n@media (scripting:none){.d{color:red}}",
        );
        let lines: Vec<usize> = w.iter().map(|x| x.0).collect();
        assert_eq!(lines, [1, 3, 5], "{w:?}");
    }

    #[test]
    fn a_report_says_each_reason_once_with_its_first_place() {
        let r = report(
            "app.css",
            ".a{filter:x}\n.b{filter:y}\n.c:has(p){color:red}",
            0,
        );
        assert_eq!(r.len(), 2);
        assert!(
            r[0].starts_with("warning: app.css:1: `filter` is not drawn (1 more)"),
            "{r:?}"
        );
        assert!(r[1].starts_with("warning: app.css:3: `:has` never matches"));
    }
}

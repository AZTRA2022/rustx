//! What may be written as a tag.
//!
//! Attributes fail closed, and tags have to as well. `<dvi>` is accepted
//! by every browser alive: it builds an `HTMLUnknownElement`, styles
//! nothing, and leaves a blank area on screen with no error anywhere.
//! That is the silence the design document forbids.

/// HTML elements, sorted.
const HTML: &[&str] = &[
    "a",
    "abbr",
    "address",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "bdi",
    "bdo",
    "blockquote",
    "br",
    "button",
    "canvas",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "del",
    "details",
    "dfn",
    "dialog",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "i",
    "iframe",
    "img",
    "input",
    "ins",
    "kbd",
    "label",
    "legend",
    "li",
    "main",
    "map",
    "mark",
    "menu",
    "meter",
    "nav",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "picture",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "section",
    "select",
    "slot",
    "small",
    "source",
    "span",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "track",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
];

/// SVG elements, so that an icon can be drawn.
const SVG: &[&str] = &[
    "circle",
    "clipPath",
    "defs",
    "ellipse",
    "g",
    "line",
    "linearGradient",
    "mask",
    "path",
    "pattern",
    "polygon",
    "polyline",
    "radialGradient",
    "rect",
    "stop",
    "svg",
    "text",
    "tspan",
    "use",
];

/// Every HTML tag the framework builds, sorted.
///
/// Lent to the language server: what an editor offers inside a `<` is
/// this list, and a second copy of it somewhere else would be a second
/// list to keep in step.
pub fn html() -> &'static [&'static str] {
    HTML
}

/// Every SVG tag, the same way.
pub fn svg() -> &'static [&'static str] {
    SVG
}

/// Elements rustx's own engine draws, beyond HTML: `<rx-editor>`, a
/// rich text editor (rustx-ui's document; `value` is its HTML), and
/// `<rx-viewport3d>`, what `<Viewport3D>` is written as (a surface the
/// application draws with wgpu, `rustx::viewport3d`).
const RUSTX: &[&str] = &["rx-editor", VIEWPORT3D_ELEMENT];

/// `<Viewport3D>`, a tag of the framework's own rather than a component.
pub const VIEWPORT3D: &str = "Viewport3D";
/// The element it becomes.
pub const VIEWPORT3D_ELEMENT: &str = "rx-viewport3d";

/// Is this a tag the framework knows how to build?
pub fn is_known(name: &str) -> bool {
    HTML.contains(&name) || SVG.contains(&name) || RUSTX.contains(&name)
}

/// Does this look like a component rather than an element?
///
/// Worth telling apart, because every TSX author will write `<Card />` on
/// their first day, and "unknown tag" would send them hunting for a typo
/// that is not there.
///
/// A name that says which library it came from — `<recharts::LineChart>`,
/// `<ui::Button>` — is a component too, whatever its first letter: no
/// HTML tag has a `::` in it, and that form is how a page picks between
/// two libraries that export the same name. There are plenty: a
/// `LineChart` is a chart in recharts and an icon in `lucide-react`.
pub fn looks_like_a_component(name: &str) -> bool {
    name.contains("::")
        || name
            .chars()
            .next()
            .is_some_and(|first| first.is_uppercase())
}

/// The known tag closest to `name`.
pub fn nearest(name: &str) -> Option<&'static str> {
    crate::attributes::closest(name, HTML.iter().chain(SVG).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fragment_is_not_a_tag_to_look_up() {
        assert!(!is_known(""));
    }

    #[test]
    fn a_typo_finds_its_neighbour() {
        assert_eq!(nearest("dvi"), Some("div"));
        assert_eq!(nearest("buton"), Some("button"));
    }

    #[test]
    fn a_pascal_case_name_is_a_component() {
        assert!(looks_like_a_component("Card"));
        assert!(!looks_like_a_component("div"));
    }
}

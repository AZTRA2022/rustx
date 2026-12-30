//! The page's look from Rust: fonts, sizes, CSS variables and whole
//! stylesheets, without writing an `index.html` or a `.css` file.
//!
//! At start, through [`Config`](crate::Config):
//!
//! ```
//! let config = rustx::Config::new("Notes")
//!     .font_face("Inter", "fonts/Inter.ttf")      // a file under assets/
//!     .font("Inter")                              // the whole page
//!     .monospace_font("JetBrains Mono")           // code, pre, kbd
//!     .font_size(15.0)                            // px, on <html>
//!     .css_var("accent", "#7f5af0")               // var(--accent)
//!     .stylesheet(".card { border-radius: 12px }");
//! ```
//!
//! While the window is open, with the functions of this module:
//!
//! ```no_run
//! rustx::style::set_var("accent", "#e11d48");
//! rustx::style::set_font("Georgia");
//! rustx::style::set("dense", "button { padding: 2px 6px }");
//! rustx::style::remove("dense");
//! ```
//!
//! What both write is ordinary CSS, put in the document after the page's
//! own sheets and after the Tailwind one, so it wins over both. Each engine
//! puts it there itself: no JavaScript runs for it.

/// One `@font-face`: a font file of the application, under a family name.
#[derive(Clone, Debug)]
pub struct FontFace {
    family: String,
    source: String,
    weight: String,
    italic: bool,
}

impl FontFace {
    /// `path` is relative to `assets/` (`"fonts/Inter.ttf"`), or a URL the
    /// engine can read. Every weight from 100 to 900 is this file unless
    /// [`weight`](Self::weight) says otherwise: right for a variable font,
    /// and for a single weight the engine takes the nearest one.
    pub fn new(family: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            family: family.into(),
            source: path.into(),
            weight: "100 900".to_string(),
            italic: false,
        }
    }

    /// The weight this file is (`400`, `700`), for a family shipped as one
    /// file per weight.
    pub fn weight(mut self, weight: u16) -> Self {
        self.weight = weight.to_string();
        self
    }

    /// This file is the italic of the family.
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub(crate) fn css(&self) -> String {
        format!(
            "@font-face {{ font-family: {}; src: url({}); font-weight: {}; font-style: {}; font-display: block; }}",
            quoted(&self.family),
            quoted(&self.source),
            self.weight,
            if self.italic { "italic" } else { "normal" }
        )
    }
}

/// `font-family` for a family name: quoted, then the generic fallbacks.
pub(crate) fn family_list(family: &str, generic: &str) -> String {
    format!("{}, {generic}", quoted(family))
}

/// The whole page's font.
pub(crate) fn font_rule(family: &str) -> String {
    format!(
        "html, body {{ font-family: {}; }}",
        family_list(family, "system-ui, sans-serif")
    )
}

/// The font of code.
pub(crate) fn monospace_rule(family: &str) -> String {
    format!(
        "code, pre, kbd, samp, textarea.code {{ font-family: {}; }}",
        family_list(family, "ui-monospace, monospace")
    )
}

/// One CSS variable on `:root`; `name` with or without its `--`.
pub(crate) fn var_rule(name: &str, value: &str) -> String {
    format!(":root {{ {}: {value}; }}", var_name(name))
}

fn var_name(name: &str) -> String {
    let name = name.trim();
    if name.starts_with("--") {
        name.to_string()
    } else {
        format!("--{name}")
    }
}

/// A CSS string, with what would end it escaped.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The rule that hides every scrollbar and stops none of the scrolling
/// (`Config::without_scrollbars`).
pub(crate) const HIDDEN_SCROLLBARS: &str = "\
    html, body, * { scrollbar-width: none !important; \
    -ms-overflow-style: none !important; } \
    html::-webkit-scrollbar, body::-webkit-scrollbar, *::-webkit-scrollbar { \
    width: 0 !important; height: 0 !important; display: none !important; }";

/// Set the CSS variable `--name` on the whole page while the window is
/// open: every `var(--name)` follows. `name` may carry its `--`.
///
/// ```no_run
/// rustx::style::set_var("accent", "#e11d48");
/// ```
pub fn set_var(name: &str, value: &str) {
    let name = var_name(name);
    crate::rustx_engine::style::set(
        &format!("var:{name}"),
        &format!(":root {{ {name}: {value}; }}"),
    );
}

/// The whole page's font, while the window is open: a family installed on
/// the machine or declared with [`Config::font_face`](crate::Config::font_face).
pub fn set_font(family: &str) {
    crate::rustx_engine::style::set("font", &font_rule(family));
}

/// The text size of the page, in pixels, on `<html>`: `rem` follow it.
pub fn set_font_size(px: f32) {
    crate::rustx_engine::style::set("font-size", &format!("html {{ font-size: {px}px; }}"));
}

/// A stylesheet of the application's, by name: set again under the same
/// name, it replaces the one before.
///
/// ```no_run
/// rustx::style::set("compact", "button { padding: 2px 6px }");
/// ```
pub fn set(name: &str, css: &str) {
    crate::rustx_engine::style::set(&format!("sheet:{name}"), css);
}

/// Take away the stylesheet [`set`] put under `name`.
pub fn remove(name: &str) {
    crate::rustx_engine::style::remove(&format!("sheet:{name}"));
}

/// Take away a variable [`set_var`] set; the page's own value comes back.
pub fn remove_var(name: &str) {
    crate::rustx_engine::style::remove(&format!("var:{}", var_name(name)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_face_is_one_rule_with_its_file() {
        assert_eq!(
            FontFace::new("Inter", "fonts/Inter.ttf")
                .weight(700)
                .italic()
                .css(),
            "@font-face { font-family: \"Inter\"; src: url(\"fonts/Inter.ttf\"); font-weight: 700; font-style: italic; font-display: block; }"
        );
    }

    #[test]
    fn a_family_ends_with_the_generic_ones() {
        assert_eq!(
            font_rule("Inter"),
            "html, body { font-family: \"Inter\", system-ui, sans-serif; }"
        );
        assert_eq!(var_rule("accent", "red"), ":root { --accent: red; }");
        assert_eq!(var_rule("--accent", "red"), ":root { --accent: red; }");
    }

    #[test]
    fn a_quote_in_a_name_does_not_end_the_string() {
        assert_eq!(quoted("a\"b"), "\"a\\\"b\"");
    }
}

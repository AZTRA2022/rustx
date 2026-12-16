//! What the native engine adds to Blitz's own user-agent stylesheet: rules
//! for what Blitz does not lay out yet, kept as narrow as the cases they
//! cover so a page's own CSS still decides everything else.

use blitz_dom::UserAgentStylesheet;

/// Blitz does not yet wrap the block children of a `display: table` box in
/// anonymous rows and cells: they are not laid out at all, and the box is
/// empty. Radix's `ScrollArea` (every shadcn/ui scroll area) puts its whole
/// content in such a box, `display: table; min-width: 100%`, so that wide
/// content widens it; a block of at least the viewport's width shows the
/// same content.
const RULES: &str = r#"
[data-radix-scroll-area-viewport] > div { display: block !important; }
"#;

/// Stylo features Blitz leaves off that pages rely on. Set before any
/// stylesheet is parsed: a selector Stylo does not know drops its whole rule.
///
/// - `:has()`: shadcn/ui's card header puts its action in a second column
///   with `has-data-[slot=card-action]:grid-cols-[1fr_auto]`, and Tailwind's
///   `has-*` variants are common in component libraries.
pub fn enable_features() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        style_config::set_pref!("layout.css.has-selector.enabled", true);
    });
}

/// Blitz's sheet, then this one (and the Stylo features, `enable_features`).
pub fn sheets() -> Vec<UserAgentStylesheet> {
    enable_features();
    vec![UserAgentStylesheet::default_sheet(), UserAgentStylesheet::parse(RULES)]
}

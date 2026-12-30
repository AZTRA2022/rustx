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
///
/// Blitz draws no `<select>` either: it is a box with the chosen option's
/// text (the option `js/dom.js` marks `data-rustx-shown`), and the list it
/// opens is a plain popup `js/dom.js` builds, styled here with the page's
/// shadcn/ui colours when it has them.
const RULES: &str = r#"
[data-radix-scroll-area-viewport] > div { display: block !important; }
select:not([multiple]) { display: inline-block; white-space: nowrap; overflow: hidden; cursor: default; vertical-align: middle; }
select:not([multiple]) option[data-rustx-shown] { display: block; background: transparent !important; color: inherit !important; }
select[multiple] option { display: block; }
rx-viewport3d { display: block; }
[data-rustx-select-list] {
  z-index: 2147483647; overflow-y: auto; padding: 4px; border-radius: 8px;
  background: var(--popover, Canvas); color: var(--popover-foreground, CanvasText);
  border: 1px solid var(--border, rgba(127,127,127,.35));
  box-shadow: 0 8px 24px rgba(0,0,0,.25); font: 14px/1.4 system-ui, sans-serif;
}
[data-rustx-option] { padding: 6px 10px; border-radius: 4px; white-space: nowrap; cursor: default; }
[data-rustx-option]:hover { background: var(--accent, rgba(127,127,127,.2)); color: var(--accent-foreground, inherit); }
[data-rustx-option][aria-selected="true"] { font-weight: 600; }
[data-rustx-option][aria-disabled="true"] { opacity: .5; }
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
        style_config::set_pref!("layout.css.text-overflow.enabled", true);
        // `filter: url(#…)`: only `url(#liquid-glass)` is drawn (see backdrop.rs).
        style_config::set_pref!("layout.css.filter-urls.enabled", true);
    });
}

/// Blitz's sheet, then this one (and the Stylo features, `enable_features`).
pub fn sheets() -> Vec<UserAgentStylesheet> {
    enable_features();
    let mut sheets = vec![
        UserAgentStylesheet::default_sheet(),
        UserAgentStylesheet::parse(RULES),
    ];
    if rustx_runtime::window::planned().transparent {
        sheets.push(UserAgentStylesheet::parse(SEE_THROUGH));
    }
    sheets
}

/// A see-through window (`Config::transparent`) shows the desktop where
/// the page paints nothing, whatever `index.html` or a template's
/// stylesheet gives `html` and `body`: the window was asked for in Rust,
/// and a stylesheet should not have to agree. The tint, if any, is the
/// engine's (`Config::tint`), not the body's. Important in a user-agent
/// sheet wins over an author's rule, important or not.
const SEE_THROUGH: &str = "html, body { background: transparent !important; }";

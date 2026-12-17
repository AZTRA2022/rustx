//! Layouts the native engine has got wrong once, measured in a real
//! document: the page's markup is built by script, as React builds it.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use serde_json::json;

/// The rectangles (x, y, width, height) of the `[data-p]` elements of
/// `markup`, laid out with `css` in an 800×600 window.
fn rects(css: &str, markup: &str) -> String {
    const MEASURE: &str = r#"
window.__rustx_react = {
  mount(name, container) {
    container.innerHTML = window.__probe;
    requestAnimationFrame(() => {
      const out = [];
      for (const el of document.querySelectorAll("[data-p]")) {
        const b = el.getBoundingClientRect();
        out.push(el.getAttribute("data-p") + "=" + [b.x, b.y, b.width, b.height].map(Math.round).join(","));
      }
      container.setAttribute("data-r", out.join(" "));
    });
  },
  unmount() {},
};
"#;
    let page =
        format!("<html><head><style>{css}</style></head><body><div id=app></div></body></html>");
    let html = blitz_html::HtmlDocument::from_html(
        &page,
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (800, 600),
        ..Default::default()
    });
    doc.set_scripts(vec![
        format!(
            "window.__probe = {};",
            serde_json::to_string(markup).unwrap()
        ),
        MEASURE.to_string(),
    ]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "Probe", {}, []])]);
    doc.run_js();
    std::thread::sleep(std::time::Duration::from_millis(30));
    doc.run_js();
    let inner = doc.inner();
    let app = inner.get_element_by_id("app").unwrap();
    inner
        .get_node(app)
        .unwrap()
        .attr(blitz_dom::LocalName::from("data-r"))
        .unwrap_or_default()
        .to_string()
}

/// shadcn's cards (`overflow: hidden`) in a dashboard grid that is a flex
/// item of a column: the rows keep the cards' height (patched taffy,
/// vendor/README.md). They were cut to their padding.
#[test]
fn a_grid_of_clipped_cards_keeps_its_rows_in_a_flex_column() {
    let css = ".scroll{display:flex;flex-direction:column;height:300px;width:400px;overflow:auto;padding:10px;gap:10px}\
        .col{display:flex;flex-direction:column;min-height:0;flex:1;gap:10px}\
        .g{display:grid;grid-template-columns:1fr 1fr;gap:8px}\
        .card{display:flex;flex-direction:column;overflow:hidden;gap:12px;padding:16px 0}\
        .card div{height:30px}\
        .rest{display:grid;min-height:200px;flex:1}";
    let card = "<div class=card><div>h</div><div>v</div><div>f</div></div>";
    let markup = format!(
        "<div class=scroll><div class=col><div style=\"height:30px\">tabs</div><div style=\"display:contents\"><div class=g data-p=grid><div class=card data-p=card><div>h</div><div>v</div><div>f</div></div>{card}{card}{card}</div></div><div class=rest data-p=rest>r</div></div></div>"
    );
    assert_eq!(
        rects(css, &markup),
        "grid=18,50,400,300 card=18,50,196,146 rest=18,360,400,200"
    );
}

/// Radix's `ScrollArea` puts its content in a `display: table` box with
/// block children, which Blitz does not lay out yet: shown as a block (the
/// native user-agent sheet, src/ua.rs).
#[test]
fn a_radix_scroll_area_shows_its_content() {
    let markup = "<div data-p=root style=\"position:relative;height:300px;width:200px;overflow:hidden\"><div data-radix-scroll-area-viewport=\"\" style=\"width:100%;height:100%;overflow:hidden scroll\"><div data-p=table style=\"min-width:100%;display:table\"><div data-p=item style=\"height:32px\">Hello</div><div style=\"height:32px\">World</div></div></div></div>";
    assert_eq!(
        rects("", markup),
        "root=8,8,200,300 table=8,8,200,64 item=8,8,200,32"
    );
}

/// `:has()` (shadcn's card header puts its action in a second column with
/// `has-data-[slot=card-action]:grid-cols-[1fr_auto]`).
#[test]
fn has_selects_a_parent_by_its_children() {
    let css = ".h{display:grid;width:400px}.h:has(>[data-slot=a]){grid-template-columns:1fr auto}.a{grid-column-start:2;grid-row:1/span 2;width:100px;height:20px}";
    let markup = "<div class=h data-p=h><div data-p=t>Title</div><div class=a data-slot=a data-p=a>x</div></div>";
    assert_eq!(
        rects(css, markup),
        "h=8,8,400,22 t=8,8,300,22 a=308,8,100,20"
    );
}

/// A `<select>` shows its chosen option (Blitz draws none: src/ua.rs and
/// js/dom.js).
#[test]
fn a_select_shows_its_chosen_option() {
    let css = "select{padding:4px 8px;font:16px sans-serif}";
    let markup = "<select data-p=select><option data-p=a value=a>Memory</option><option data-p=b value=b selected>CPU</option></select>";
    assert_eq!(
        rects(css, markup),
        "select=8,8,47,30 a=8,8,0,0 b=16,12,31,22"
    );
}

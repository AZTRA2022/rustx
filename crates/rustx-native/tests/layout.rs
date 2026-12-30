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

/// `rects` parsed: name to (x, y, width, height).
fn parsed(rects: &str) -> std::collections::HashMap<String, [i64; 4]> {
    rects
        .split_whitespace()
        .filter_map(|part| {
            let (name, numbers) = part.split_once('=')?;
            let n: Vec<i64> = numbers.split(',').filter_map(|v| v.parse().ok()).collect();
            Some((name.to_string(), [n[0], n[1], n[2], n[3]]))
        })
        .collect()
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
    // What text measures (the tabs' line) depends on the system's font;
    // what the fix is about does not: the cards keep their height and the
    // rest starts below the grid.
    let r = parsed(&rects(css, &markup));
    let (grid, card, rest) = (r["grid"], r["card"], r["rest"]);
    assert_eq!((grid[0], grid[2], grid[3]), (18, 400, 300), "{r:?}");
    assert_eq!((card[1], card[2], card[3]), (grid[1], 196, 146), "{r:?}");
    assert_eq!(
        (rest[1], rest[2], rest[3]),
        (grid[1] + 310, 400, 200),
        "{r:?}"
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
    // The action is in a second column of 100px; the title fills the rest.
    let r = parsed(&rects(css, markup));
    let (h, t, a) = (r["h"], r["t"], r["a"]);
    assert_eq!((h[0], h[1], h[2]), (8, 8, 400), "{r:?}");
    assert_eq!((t[0], t[1], t[2]), (8, 8, 300), "{r:?}");
    assert_eq!(a, [308, 8, 100, 20], "{r:?}");
    assert_eq!(h[3], t[3].max(20), "{r:?}");
}

/// A `<select>` shows its chosen option (Blitz draws none: src/ua.rs and
/// js/dom.js).
#[test]
fn a_select_shows_its_chosen_option() {
    let css = "select{padding:4px 8px;font:16px sans-serif}";
    let markup = "<select data-p=select><option data-p=a value=a>Memory</option><option data-p=b value=b selected>CPU</option></select>";
    // The chosen option is shown, inside the padding; the other is not.
    let r = parsed(&rects(css, markup));
    let (select, a, b) = (r["select"], r["a"], r["b"]);
    assert_eq!(a[2..], [0, 0], "{r:?}");
    assert_eq!((b[0], b[1]), (select[0] + 8, select[1] + 4), "{r:?}");
    assert!(b[2] > 20 && b[3] > 10, "CPU is drawn: {r:?}");
    assert!(select[2] >= b[2] + 16 && select[3] >= b[3] + 8, "{r:?}");
}

/// A transformed ancestor moves the box (B-064): a popper anchored in a
/// dialog centred by `translate(-50%,-50%)` was off by half the dialog.
#[test]
fn a_transformed_ancestor_moves_the_bounding_rect() {
    let markup = "<div style=\"position:fixed;left:400px;top:300px;width:200px;height:100px;transform:translate(-50%,-50%)\"><div data-p=in style=\"margin-left:20px;width:10px;height:10px\"></div><div data-p=big style=\"width:10px;height:10px;transform:scale(2)\"></div></div><div data-p=plain style=\"width:10px;height:10px\"></div>";
    let r = parsed(&rects("", markup));
    assert_eq!(r["in"], [320, 250, 10, 10], "{r:?}");
    assert_eq!(r["big"], [295, 255, 20, 20], "{r:?}");
    assert_eq!(r["plain"], [8, 8, 10, 10], "{r:?}");
}

/// `offsetTop` and `offsetLeft` count from the `offsetParent`, not from the
/// window (Radix's Select lined its list up with them, and put it at the top
/// of the window).
#[test]
fn offsets_count_from_the_offset_parent() {
    let css = "#p{position:relative;margin:50px 0 0 30px;padding:10px} #c{margin-top:5px;height:20px;width:40px}";
    let markup = "<div id=p><div id=c data-p=c></div></div>";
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
    doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ container.innerHTML = {}; requestAnimationFrame(() => {{ const c = document.getElementById('c'); container.setAttribute('data-r', [c.offsetLeft, c.offsetTop, c.offsetWidth, c.offsetHeight, c.offsetParent && c.offsetParent.id].join(',')); }}); }}, unmount() {{}} }};",
        serde_json::to_string(markup).unwrap()
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "Probe", {}, []])]);
    doc.run_js();
    std::thread::sleep(std::time::Duration::from_millis(30));
    doc.run_js();
    let inner = doc.inner();
    let app = inner.get_element_by_id("app").unwrap();
    let said = inner
        .get_node(app)
        .unwrap()
        .attr(blitz_dom::LocalName::from("data-r"))
        .unwrap_or_default()
        .to_string();
    assert_eq!(said, "10,15,40,20,p");
}

/// `rustx::menu::show`'s placement: a menu that would cross the window's
/// right or bottom edge opens to the left of the point and above it. Stylo
/// resolves the `clamp` against the window's size.
#[test]
fn a_menu_near_the_edge_flips_to_stay_in_the_window() {
    let flip = |at: f64, size: f64, window: &str| {
        format!(
            "max(0px,calc({at}px - clamp(0px,calc(({at}px + {size}px - {window}) * 1000),{size}px)))"
        )
    };
    let at = |x: f64, y: f64| {
        format!(
            "position:fixed;width:200px;height:100px;left:{};top:{}",
            flip(x, 200.0, "100vw"),
            flip(y, 100.0, "100vh")
        )
    };
    let got = parsed(&rects(
        "",
        &format!(
            "<div data-p=fits style=\"{}\"></div><div data-p=corner style=\"{}\"></div>",
            at(100.0, 50.0),
            at(750.0, 550.0)
        ),
    ));
    assert_eq!(got["fits"], [100, 50, 200, 100]);
    assert_eq!(got["corner"], [550, 450, 200, 100]);
}

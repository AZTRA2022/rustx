//! `<select>`, which Blitz does not draw (src/ua.rs and js/dom.js), and the
//! hit test of a flattened element (vendor/blitz-dom).
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use serde_json::json;

fn run(markup_script: &str) -> rustx_native::NativeDoc {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body style=\"margin:0\"><div id=app></div></body></html>",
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
        "window.__rustx_react = {{ mount(name, container) {{ {markup_script} }}, unmount() {{}} }};"
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    doc.run_js();
    doc
}

fn result(doc: &rustx_native::NativeDoc) -> String {
    let inner = doc.inner();
    let app = inner.get_element_by_id("app").unwrap();
    inner
        .get_node(app)
        .unwrap()
        .attr(blitz_dom::LocalName::from("data-r"))
        .unwrap_or_default()
        .to_string()
}

/// A press on the field opens the list (heard on the document, as a page's
/// own outside-click handlers hear it), and a pick changes the value with
/// `change`.
#[test]
fn a_select_opens_its_list_and_picks() {
    let doc = run(r#"
  container.innerHTML = "<select><option value=a>A</option><option value=b>B</option></select>";
  const s = container.querySelector("select");
  const log = [];
  document.addEventListener("mousedown", () => log.push("document"), true);
  s.addEventListener("change", () => log.push("change:" + s.value));
  s.dispatchEvent(new Event("mousedown", { bubbles: true }));
  const list = document.querySelector("[data-rustx-select-list]");
  log.push("list:" + (list ? list.childNodes.length : 0));
  if (list) list.lastChild.dispatchEvent(new Event("click", { bubbles: true }));
  log.push("open:" + !!document.querySelector("[data-rustx-select-list]"));
  container.setAttribute("data-r", log.join(" "));
"#);
    assert_eq!(result(&doc), "document list:2 change:b open:false");
}

/// An element at `scaleX(0)` covers nothing: the button under it takes the
/// click point.
#[test]
fn a_flattened_element_is_not_hit() {
    let mut doc = run(r#"
  container.innerHTML = "<div style='position:absolute;inset:0;transform:scaleX(0);z-index:5'></div><button id=b style='width:200px;height:50px'>B</button>";
"#);
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::default());
    let inner = doc.inner();
    let button = inner.query_selector("#b").unwrap().unwrap();
    let hit = inner.hit(20.0, 20.0).map(|h| h.node_id);
    let under = hit.is_some_and(|h| {
        h == button || inner.get_node(h).is_some_and(|n| n.parent == Some(button))
    });
    assert!(under, "hit {hit:?}, button {button}");
}

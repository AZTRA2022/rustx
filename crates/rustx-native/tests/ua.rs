//! Rules of the native user-agent sheet, checked on the layout they fix.
#![cfg(feature = "js")]
use serde_json::json;
use blitz_dom::Document as _;
/// Radix's `ScrollArea` puts its content in a `display: table` box with
/// block children, which Blitz does not lay out yet: shown as a block.
#[test]
fn a_radix_scroll_area_shows_its_content() {
    const S: &str = r#"
window.__rustx_react = {
  mount(name, container) {
    container.innerHTML = '<div id=root style="position:relative;height:300px;width:200px;overflow:hidden"><div id=vp data-radix-scroll-area-viewport="" style="width:100%;height:100%;overflow:hidden scroll;scrollbar-width:none"><div id=tbl style="min-width:100%;display:table"><div id=item style="height:32px">Hello</div><div style="height:32px">World</div></div></div></div>';
    const r = (id) => { const b = document.getElementById(id).getBoundingClientRect(); return id + "=" + [b.x,b.y,b.width,b.height].map(Math.round).join(","); };
    requestAnimationFrame(() => document.getElementById("root").setAttribute("data-r", [r("root"), r("vp"), r("tbl"), r("item")].join(" ")));
  },
  unmount(c) {},
};
"#;
    let html = blitz_html::HtmlDocument::from_html("<html><body><div id=app></div></body></html>", blitz_dom::DocumentConfig { ua_stylesheets: rustx_native::user_agent_sheets(), ..Default::default() });
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport { window_size: (800, 600), ..Default::default() });
    doc.set_scripts(vec![S.to_string()]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "X", {}, []])]);
    doc.run_js();
    std::thread::sleep(std::time::Duration::from_millis(30));
    doc.run_js();
    let inner = doc.inner();
    let id = inner.get_element_by_id("root").unwrap();
    let rects = inner.get_node(id).unwrap().attr(blitz_dom::LocalName::from("data-r")).map(String::from);
    assert_eq!(rects.as_deref(), Some("root=8,8,200,300 vp=8,8,200,300 tbl=8,8,200,64 item=8,8,200,32"));
}

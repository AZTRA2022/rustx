//! Web APIs the native window gives pages: storage, media queries,
//! structured clone, Blob, Request.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use serde_json::json;

fn run(script: &str) -> String {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig { ua_stylesheets: rustx_native::user_agent_sheets(), ..Default::default() },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport { window_size: (800, 600), ..Default::default() });
    doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ const out = []; {script}; container.setAttribute('data-r', out.join(' ')); }}, unmount() {{}} }};"
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    doc.run_js();
    let inner = doc.inner();
    let app = inner.get_element_by_id("app").unwrap();
    inner.get_node(app).unwrap().attr(blitz_dom::LocalName::from("data-r")).unwrap_or_default().to_string()
}

#[test]
fn session_storage_keeps_strings_and_reads_as_properties() {
    let got = run("sessionStorage.setItem('a', 1); sessionStorage.b = 'x'; out.push(sessionStorage.getItem('a'), sessionStorage.b, sessionStorage.length, sessionStorage.getItem('none')); sessionStorage.removeItem('a'); out.push(sessionStorage.length)");
    assert_eq!(got, "1 x 2  1");
}

#[test]
fn media_queries_read_the_window() {
    let got = run("out.push(matchMedia('(min-width: 768px)').matches, matchMedia('(min-width: 1024px)').matches, matchMedia('(max-width: 40rem), (orientation: landscape)').matches, matchMedia('print').matches)");
    assert_eq!(got, "true false true false");
}

#[test]
fn structured_clone_copies_deeply_and_keeps_cycles() {
    let got = run("const a = { d: new Date(5), m: new Map([[1, [2]]]), s: new Set([3]) }; a.self = a; const b = structuredClone(a); out.push(b !== a, b.self === b, b.d.getTime(), b.m.get(1)[0], b.s.has(3), b.m.get(1) !== a.m.get(1)); try { structuredClone(() => 1); } catch (e) { out.push(e.name); }");
    assert_eq!(got, "true true 5 2 true true DataCloneError");
}

#[test]
fn blobs_and_requests() {
    let got = run("const b = new Blob(['hé', new Uint8Array([33])], { type: 'text/plain' }); out.push(b.size, b.type); const r = new Request('/x.json', { method: 'post' }); out.push(r.method, r.url, new Request(r).method)");
    assert_eq!(got, "4 text/plain POST /x.json POST");
}

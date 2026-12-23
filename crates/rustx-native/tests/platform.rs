//! The platform objects a page takes for granted and QuickJS does not have:
//! `URL`, `URLSearchParams`, `AbortController`, `crypto` (js/dom.js).
//! TipTap's image upload stopped at the first of them, in silence.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use serde_json::json;

fn run(script: &str) -> String {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ let r; try {{ r = (() => {{ {script} }})(); }} catch (e) {{ r = 'threw ' + e; }} container.setAttribute('data-r', String(r)); }}, unmount() {{}} }};"
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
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

#[test]
fn a_url_is_parsed_resolved_and_written_back() {
    assert_eq!(
        run(
            "const u = new URL('../b/./c?x=1 2#h', 'https://Ex.com:443/a/z/'); \
             return [u.href, u.origin, u.searchParams.get('x'), new URL('/p', u).href, new URL('mailto:a@b').pathname, URL.canParse('nope')].join(' ');"
        ),
        "https://ex.com/a/b/c?x=1%202#h https://ex.com 1 2 https://ex.com/p a@b false"
    );
}

#[test]
fn search_params_encode_as_a_form_and_write_through_to_the_url() {
    assert_eq!(
        run(
            "const u = new URL('http://h/?b=2&a=1'); u.searchParams.append('c', 'x y&z'); u.searchParams.sort(); return u.search;"
        ),
        "?a=1&b=2&c=x+y%26z"
    );
}

#[test]
fn an_aborted_signal_removes_its_listener_and_tells_its_reason() {
    assert_eq!(
        run(
            "const c = new AbortController(), t = new EventTarget(); let n = 0; \
             t.addEventListener('x', () => n++, { signal: c.signal }); c.abort(); t.dispatchEvent(new Event('x')); \
             return [n, c.signal.aborted, c.signal.reason.name, AbortSignal.abort('r').reason].join(' ');"
        ),
        "0 true AbortError r"
    );
}

#[test]
fn random_uuids_are_version_4_and_differ() {
    assert_eq!(
        run("const a = crypto.randomUUID(), b = crypto.randomUUID(); \
             return /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(a) && a !== b && crypto.getRandomValues(new Uint32Array(4)).some((x) => x !== 0);"),
        "true"
    );
}

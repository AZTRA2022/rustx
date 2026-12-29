//! Web APIs the native window gives pages: storage, media queries,
//! structured clone, Blob, Request.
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
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (800, 600),
        ..Default::default()
    });
    doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ const out = []; {script}; container.setAttribute('data-r', out.join(' ')); }}, unmount() {{}} }};"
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
fn session_storage_keeps_strings_and_reads_as_properties() {
    let got = run(
        "sessionStorage.setItem('a', 1); sessionStorage.b = 'x'; out.push(sessionStorage.getItem('a'), sessionStorage.b, sessionStorage.length, sessionStorage.getItem('none')); sessionStorage.removeItem('a'); out.push(sessionStorage.length)",
    );
    assert_eq!(got, "1 x 2  1");
}

#[test]
fn media_queries_read_the_window() {
    let got = run(
        "out.push(matchMedia('(min-width: 768px)').matches, matchMedia('(min-width: 1024px)').matches, matchMedia('(max-width: 40rem), (orientation: landscape)').matches, matchMedia('print').matches)",
    );
    assert_eq!(got, "true false true false");
}

#[test]
fn structured_clone_copies_deeply_and_keeps_cycles() {
    let got = run(
        "const a = { d: new Date(5), m: new Map([[1, [2]]]), s: new Set([3]) }; a.self = a; const b = structuredClone(a); out.push(b !== a, b.self === b, b.d.getTime(), b.m.get(1)[0], b.s.has(3), b.m.get(1) !== a.m.get(1)); try { structuredClone(() => 1); } catch (e) { out.push(e.name); }",
    );
    assert_eq!(got, "true true 5 2 true true DataCloneError");
}

#[test]
fn blobs_and_requests() {
    let got = run(
        "const b = new Blob(['hé', new Uint8Array([33])], { type: 'text/plain' }); out.push(b.size, b.type); const r = new Request('/x.json', { method: 'post' }); out.push(r.method, r.url, new Request(r).method)",
    );
    assert_eq!(got, "4 text/plain POST /x.json POST");
}

/// `fillText` draws, `measureText` measures with the real font: wider text
/// is wider, and a bigger font is taller.
#[test]
fn canvas_text_is_drawn_and_measured() {
    let got = run(
        "const c = document.createElement('canvas'); c.width = 120; c.height = 40; document.body.appendChild(c); const g = c.getContext('2d'); g.font = '20px sans-serif'; g.fillStyle = '#ff0000'; g.textBaseline = 'top'; g.fillText('Hello', 2, 2); const d = g.getImageData(0, 0, 120, 40).data; let red = 0; for (let i = 0; i < d.length; i += 4) if (d[i] > 128 && d[i + 3] > 128) red++; const a = g.measureText('Hi').width, b = g.measureText('Hi there').width; g.font = '40px sans-serif'; const big = g.measureText('Hi'); out.push(red > 40, b > a, big.width > a, big.actualBoundingBoxAscent > 20)",
    );
    assert_eq!(got, "true true true true");
}

#[test]
fn query_selector_reads_quoted_values_with_spaces() {
    let got = run(
        "container.innerHTML = '<button aria-label=\"New project\">+</button><i data-x=\"a, b\"></i>'; out.push(!!document.querySelector('[aria-label=\"New project\"]'), !!container.querySelector(\"[aria-label='New project']\"), document.querySelectorAll('[data-x=\"a, b\"]').length)",
    );
    assert_eq!(got, "true true 1");
}

#[test]
fn selectors_level_4() {
    let got = run(
        r#"container.innerHTML = '<ul id=l><li class="a hover:bg-x">1</li><li class=b data-k="x y">2</li><li class=c><b>3</b></li><li>4</li></ul><p lang=fr-CA></p>';
      const n = (s) => container.querySelectorAll(s).length;
      out.push(n('ul > li'), n('ul  >li.b'), n('li + li'), n('li.a ~ li'), n('li:nth-child(2n+1)'), n('li:nth-child(odd of :not(.a))'), n('li:last-child'), n('li:has(> b)'), n('ul:has(li.c b)'), n(':is(.a, .b)'), n('li:not(.a, .b)'), n('.hover\\:bg-x'), n('[data-k~=y]'), n('[DATA-K="X Y" i]'), n('li:first-of-type'), n('p:lang(fr)'), n('li::before'), n('#l li:empty'));
      try { container.querySelector('li >'); out.push('no error'); } catch (e) { out.push(e.name); }"#,
    );
    assert_eq!(got, "4 1 3 3 2 2 1 1 1 2 2 1 1 1 1 1 0 0 SyntaxError");
}

/// The body's text is the whole document's, React islands included.
#[test]
fn the_body_text_includes_the_islands() {
    let got = run(
        "container.innerHTML = '<b>fox-character</b>'; out.push(document.body.textContent.includes('fox-character'))",
    );
    assert_eq!(got, "true");
}

/// A draggable element dragged onto a drop zone: the zone hears the drop
/// with the data, the source hears dragend, and no click follows.
#[test]
fn an_element_drags_and_drops_in_the_window() {
    let got = run(
        r#"container.innerHTML = '<div id=src draggable=true style="position:absolute;left:0;top:0;width:50px;height:50px"></div><div id=zone style="position:absolute;left:100px;top:0;width:50px;height:50px"></div>';
      const src = container.querySelector('#src'), zone = container.querySelector('#zone'); const log = [];
      src.addEventListener('dragstart', (e) => { e.dataTransfer.setData('text/plain', 'card-7'); e.dataTransfer.effectAllowed = 'move'; log.push('start'); });
      zone.addEventListener('dragenter', () => log.push('enter'));
      zone.addEventListener('dragover', (e) => { e.preventDefault(); log.push('over:' + e.dataTransfer.getData('text/plain') + ':' + e.dataTransfer.types.join()); });
      zone.addEventListener('drop', (e) => { e.preventDefault(); log.push('drop:' + e.dataTransfer.getData('text/plain')); });
      src.addEventListener('dragend', (e) => log.push('end:' + e.dataTransfer.dropEffect));
      src.addEventListener('click', () => log.push('click'));
      const p = (type, x) => src.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: 20, button: 0, buttons: 1, pointerId: 1 }));
      p('pointerdown', 20); p('pointermove', 30); p('pointermove', 120); p('pointerup', 120); src.click();
      out.push(log.join(' '), document.elementFromPoint(120, 20) === zone)"#,
    );
    assert_eq!(
        got,
        "start enter over::text/plain drop:card-7 end:move true"
    );
}

/// motion makes its transform animations with `new Animation()` and starts
/// them by setting `startTime`, as the spec allows.
#[test]
fn setting_the_start_time_plays_an_animation() {
    let got = run(r#"
        const el = document.createElement("div");
        container.appendChild(el);
        const a = new Animation(new KeyframeEffect(el, [{ opacity: 0 }, { opacity: 1 }], { duration: 1000 }));
        out.push(a.playState, String(a.startTime));
        a.startTime = document.timeline.currentTime - 500;
        out.push(a.playState, String(Math.round(a.currentTime / 100) * 100), el.style.opacity !== "");
        a.startTime = null;
        out.push(a.playState);
        // What `instanceof NodeList` asks of a query's answer.
        out.push(document.querySelectorAll("div") instanceof NodeList, el.children instanceof HTMLCollection, {} instanceof NodeList);
    "#);
    assert_eq!(got, "idle null running 500 true paused true true false");
}

#[test]
fn scroll_into_view_scrolls_the_panel_it_is_in() {
    // A 100 px panel of twenty 50 px rows: the sixteenth row starts at 750.
    let out = run("const box = document.createElement('div'); \
         box.style.cssText = 'height:100px;overflow:auto'; \
         for (let i = 0; i < 20; i++) { const r = document.createElement('div'); r.style.height = '50px'; box.appendChild(r); } \
         container.appendChild(box); \
         box.children[15].scrollIntoView(); out.push(box.scrollTop); \
         box.children[1].scrollIntoView({block: 'nearest'}); out.push(box.scrollTop); \
         box.children[19].scrollIntoView({block: 'end'}); out.push(box.scrollTop)");
    assert_eq!(out, "750 50 900");
}

#[test]
fn interfaces_libraries_test_against_exist() {
    // floating-ui and Radix ask `instanceof ShadowRoot`; a missing class threw
    // in the middle of their pointer handlers, and a popover never closed.
    let out = run(
        "const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); \
         out.push(typeof ShadowRoot, container instanceof ShadowRoot, svg instanceof SVGGraphicsElement, svg instanceof SVGSVGElement, container instanceof SVGGraphicsElement)",
    );
    assert_eq!(out, "function false true true false");
}

/// R12: `prefers-color-scheme` reads the window's colour scheme, the one
/// the CSS uses, and a change of it reaches `change` listeners.
#[test]
fn color_scheme_queries_follow_the_window_scheme() {
    use blitz_traits::shell::ColorScheme;
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (800, 600),
        color_scheme: ColorScheme::Dark,
        ..Default::default()
    });
    doc.set_scripts(vec![
        "window.__rustx_react = { mount(name, container) { \
           const q = matchMedia('(prefers-color-scheme: dark)'); \
           const out = [q.matches]; \
           q.addEventListener('change', (e) => { out.push(e.matches); container.setAttribute('data-r', out.join(' ')); }); \
           container.setAttribute('data-r', out.join(' ')); }, unmount() {} };"
            .into(),
    ]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    doc.run_js();
    doc.inner_mut().viewport_mut().color_scheme = ColorScheme::Light;
    doc.run_js();
    let inner = doc.inner();
    let app = inner.get_element_by_id("app").unwrap();
    let got = inner
        .get_node(app)
        .unwrap()
        .attr(blitz_dom::LocalName::from("data-r"))
        .unwrap_or_default()
        .to_string();
    assert_eq!(got, "true false");
}

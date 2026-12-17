//! A node the page's scripts made and then let go of — a tooltip shown once,
//! a row scrolled away — is freed in Blitz too: Blitz walks its whole node
//! table each frame, so nodes kept for nothing made the window slower the
//! longer it was used.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use serde_json::json;

fn session(script: &str) -> rustx_native::NativeDoc {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ {script} }}, unmount() {{}} }};"
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    doc.run_js();
    doc
}

fn nodes(doc: &mut rustx_native::NativeDoc) -> usize {
    doc.inner().tree().len()
}

/// The node count once the timer that lets go has fired and a collection
/// has run: waited for, not slept on, since a loaded machine fires it late.
fn settled(doc: &mut rustx_native::NativeDoc, before: usize) -> usize {
    let mut after = before;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while after >= 100 && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(100));
        doc.run_js();
        doc.collect_garbage();
        doc.run_js();
        after = nodes(doc);
    }
    after
}

#[test]
fn removed_nodes_nobody_holds_are_freed() {
    // 200 popovers shown and removed, and 200 made and never shown, held
    // until a timer lets go of them.
    let mut doc = session(
        "let held = []; \
         for (let i = 0; i < 200; i++) { \
           const pop = document.createElement('div'); pop.innerHTML = '<p>tip <b>' + i + '</b></p>'; \
           document.body.appendChild(pop); pop.remove(); held.push(pop); \
           const never = document.createElement('span'); never.textContent = 'never shown'; held.push(never); \
         } \
         setTimeout(() => { held = null; }, 3000);",
    );
    doc.collect_garbage();
    doc.run_js();
    let before = nodes(&mut doc);
    let after = settled(&mut doc, before);
    assert!(before > 1000, "held nodes are kept: {before}");
    assert!(after < 100, "{before} nodes before, {after} after");
}

#[test]
fn a_removed_node_still_held_is_kept_and_can_come_back() {
    let mut doc = session(
        "const pop = document.createElement('div'); pop.id = 'pop'; pop.textContent = 'back'; \
         document.body.appendChild(pop); pop.remove(); \
         setTimeout(() => document.body.appendChild(pop), 50);",
    );
    doc.collect_garbage();
    std::thread::sleep(std::time::Duration::from_millis(80));
    doc.run_js();
    let inner = doc.inner();
    let pop = inner
        .get_element_by_id("pop")
        .expect("the kept node is in the page again");
    assert_eq!(inner.get_node(pop).unwrap().text_content(), "back");
}

#[test]
fn an_observer_left_watching_nothing_does_not_keep_what_it_saw() {
    // Radix's `useSize`: observe, then unobserve on unmount, never disconnect.
    let mut doc = session(
        "let held = []; \
         for (let i = 0; i < 100; i++) { \
           const pop = document.createElement('div'); pop.innerHTML = '<p>tip <b>' + i + '</b></p>'; \
           document.body.appendChild(pop); \
           const ro = new ResizeObserver(() => pop.title = 'seen'); ro.observe(pop); \
           held.push(() => { ro.unobserve(pop); pop.remove(); }); \
         } \
         setTimeout(() => { for (const close of held) close(); held = null; }, 3000);",
    );
    doc.collect_garbage();
    doc.run_js();
    let before = nodes(&mut doc);
    let after = settled(&mut doc, before);
    assert!(before > 500, "shown nodes are kept: {before}");
    assert!(after < 100, "{before} nodes before, {after} after");
}

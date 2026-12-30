//! R9: mounting 10,000 rows, with the commands handed over as JSON (the
//! wire format) or typed (what the native engine now reads).
//! `cargo test --release -p rustx-native --test ops_cost -- --ignored --nocapture --test-threads 1`.

use rustx_dom::{AttributeValue, Element};

fn rows() -> Element {
    let mut list = Element::tag("ul");
    for n in 0..10_000 {
        list = list.child(
            Element::tag("li")
                .key(n.to_string())
                .attribute("class", AttributeValue::Text("row".into()))
                .child(Element::Text(format!("Row {n}")))
                .build(),
        );
    }
    list.build()
}

fn mount(typed: bool) -> (f64, usize) {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body><div id=app></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    rustx_runtime::engine::ready(vec!["app".into()]);
    let started = std::time::Instant::now();
    rustx_runtime::render::mount_app(rows, "app").expect("mounted");
    let applied = if typed {
        doc.apply_ops(&rustx_runtime::engine::take_typed_ops())
    } else {
        doc.apply(&rustx_runtime::engine::take_ops())
    };
    (started.elapsed().as_secs_f64() * 1e3, applied)
}

#[test]
#[ignore = "a measurement, run by hand"]
fn json() {
    let (ms, applied) = mount(false);
    eprintln!("json:  {applied} commands, render + hand over + apply {ms:.1} ms");
}

#[test]
#[ignore = "a measurement, run by hand"]
fn typed() {
    let (ms, applied) = mount(true);
    eprintln!("typed: {applied} commands, render + hand over + apply {ms:.1} ms");
}

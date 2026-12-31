//! What one row's update costs in style and layout on a page of 10,000
//! rows: its text, then its class, as the runtime's commands write them.
//! `cargo test --release -p rustx-native --test row_update -- --ignored --nocapture`.

use blitz_dom::Document as _;
use serde_json::json;
use std::time::Instant;

fn resolve(doc: &mut rustx_native::NativeDoc) -> f64 {
    let started = Instant::now();
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    started.elapsed().as_secs_f64() * 1e3
}

#[test]
#[ignore = "a measurement, run by hand"]
fn one_row_of_ten_thousand() {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>.row{padding:2px}.on{color:red}</style></head><body><div id=app></div></body></html>",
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
    let mut ops = vec![json!(["by", 1, "app"]), json!(["el", 2, "ul"])];
    for i in 0..10_000u64 {
        let (li, tx) = (10 + i * 2, 11 + i * 2);
        ops.push(json!(["el", li, "li"]));
        ops.push(json!(["sa", li, "class", "row"]));
        ops.push(json!(["tx", tx, format!("row {i}")]));
        ops.push(json!(["ap", li, tx]));
        ops.push(json!(["ap", 2, li]));
    }
    ops.push(json!(["ap", 1, 2]));
    doc.apply(&ops);
    let first = resolve(&mut doc);
    let (mut texts, mut classes) = (Vec::new(), Vec::new());
    for k in 0..20u64 {
        let (li, tx) = (10 + k * 1000, 11 + k * 1000);
        assert_eq!(doc.apply(&[json!(["st", tx, format!("changed {k}")])]), 1);
        texts.push(resolve(&mut doc));
        assert_eq!(doc.apply(&[json!(["sa", li, "class", "row on"])]), 1);
        classes.push(resolve(&mut doc));
    }
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[v.len() / 2], v[v.len() - 1])
    };
    let ((t, tw), (c, cw)) = (median(texts), median(classes));
    eprintln!(
        "10000 rows: first style and layout {first:.1} ms; one row's text {t:.2} ms median ({tw:.2} worst), its class {c:.2} ms ({cw:.2})"
    );
}

/// A document of a list and a paragraph, the texts given, laid out.
fn page_with(texts: &[&str; 3]) -> rustx_native::NativeDoc {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>body{margin:0;width:120px;font:14px sans-serif} li{padding:2px}</style></head><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (200, 400),
        ..Default::default()
    });
    doc.apply(&[
        json!(["by", 1, "app"]),
        json!(["el", 2, "ul"]),
        json!(["el", 3, "li"]),
        json!(["sa", 3, "id", "a"]),
        json!(["tx", 4, texts[0]]),
        json!(["el", 5, "li"]),
        json!(["sa", 5, "id", "b"]),
        json!(["tx", 6, "after"]),
        json!(["el", 7, "p"]),
        json!(["sa", 7, "id", "p"]),
        json!(["el", 8, "span"]),
        json!(["tx", 9, texts[1]]),
        json!(["tx", 10, texts[2]]),
        json!(["ap", 3, 4]),
        json!(["ap", 5, 6]),
        json!(["ap", 2, 3]),
        json!(["ap", 2, 5]),
        json!(["ap", 8, 9]),
        json!(["ap", 7, 8]),
        json!(["ap", 7, 10]),
        json!(["ap", 1, 2]),
        json!(["ap", 1, 7]),
    ]);
    resolve(&mut doc);
    doc
}

/// Where and how big `#id` is.
fn rect(doc: &mut rustx_native::NativeDoc, id: &str) -> (f32, f32, f32, f32) {
    let node = doc
        .inner_mut()
        .query_selector(&format!("#{id}"))
        .unwrap()
        .unwrap();
    let inner = doc.inner();
    let l = inner.get_node(node).unwrap().final_layout();
    (l.location.x, l.location.y, l.size.width, l.size.height)
}

#[test]
fn a_text_changed_in_a_row_or_a_span_lays_out_as_a_fresh_page() {
    let long = "a much longer text that wraps over several lines here";
    let mut doc = page_with(&["short", "x", " tail"]);
    doc.apply(&[
        json!(["st", 4, long]),
        json!(["st", 9, "a span grown long enough to wrap"]),
    ]);
    resolve(&mut doc);
    let mut fresh = page_with(&[long, "a span grown long enough to wrap", " tail"]);
    for id in ["a", "b", "p"] {
        assert_eq!(rect(&mut doc, id), rect(&mut fresh, id), "#{id}");
    }
    // and back
    doc.apply(&[json!(["st", 4, "short"]), json!(["st", 9, "x"])]);
    resolve(&mut doc);
    let mut fresh = page_with(&["short", "x", " tail"]);
    for id in ["a", "b", "p"] {
        assert_eq!(rect(&mut doc, id), rect(&mut fresh, id), "#{id}");
    }
}

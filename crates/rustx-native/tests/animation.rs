//! CSS animations and transitions advance with the frame's time, as in a
//! browser: Stylo samples them when the document is resolved at `now`.

use blitz_dom::Document as _;
use blitz_traits::time::Timestamp;
use std::time::Duration;

fn at(ms: u64) -> Timestamp {
    Timestamp::from_duration(Duration::from_millis(ms))
}

fn opacity(doc: &mut rustx_native::NativeDoc, ms: u64) -> f32 {
    let mut inner = doc.inner_mut();
    inner.resolve_frame(at(ms));
    let node = inner
        .query_selector("#box")
        .ok()
        .flatten()
        .expect("the box");
    inner
        .resolved_style_value(node, "opacity")
        .parse()
        .unwrap_or(f32::NAN)
}

#[test]
fn a_keyframe_animation_moves_with_time() {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>@keyframes fade { from { opacity: 0 } to { opacity: 1 } } #box { width: 10px; height: 10px; animation: fade 1000ms linear both }</style></head><body><div id=box></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    let start = opacity(&mut doc, 0);
    let half = opacity(&mut doc, 500);
    let end = opacity(&mut doc, 1200);
    eprintln!("opacity at 0, 500, 1200 ms: {start} {half} {end}");
    assert!(start < 0.1, "starts transparent: {start}");
    assert!((0.3..0.7).contains(&half), "half way at 500 ms: {half}");
    assert!(end > 0.95, "opaque at the end: {end}");
    assert!(doc.inner().is_animating() || end > 0.95);
}

#[test]
fn a_transition_runs_when_a_class_changes() {
    use serde_json::json;
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>#box { width: 10px; height: 10px; opacity: 0; transition: opacity 1000ms linear } #box.on { opacity: 1 }</style></head><body><div id=app></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.apply(&[
        json!(["by", 1, "app"]),
        json!(["el", 2, "div"]),
        json!(["sa", 2, "id", "box"]),
        json!(["ap", 1, 2]),
    ]);
    assert!(opacity(&mut doc, 0) < 0.05);
    // What a click handler does: a class.
    doc.apply(&[json!(["sa", 2, "class", "on"])]);
    let begun = opacity(&mut doc, 100);
    let half = opacity(&mut doc, 600);
    let end = opacity(&mut doc, 1300);
    eprintln!("transition at 100, 600, 1300 ms: {begun} {half} {end}");
    assert!(begun < 0.2, "starts from where it was: {begun}");
    assert!((0.3..0.7).contains(&half), "half way: {half}");
    assert!(end > 0.95, "arrives: {end}");
}

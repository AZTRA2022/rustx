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

fn height(doc: &mut rustx_native::NativeDoc, ms: u64) -> f32 {
    let mut inner = doc.inner_mut();
    inner.resolve_frame(at(ms));
    let node = inner
        .query_selector("#box")
        .ok()
        .flatten()
        .expect("the box");
    inner
        .get_client_bounding_rect(node)
        .map_or(f32::NAN, |r| r.height as f32)
}

/// Radix's accordion as tw-animate-css animates it: from 0 to the height
/// Radix measured, then the element's own (auto) height once it ends.
#[test]
fn an_accordion_opens_to_its_measured_height_and_keeps_it() {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>@keyframes accordion-down { from { height: 0; } to { height: var(--radix-accordion-content-height,var(--bits-accordion-content-height,auto)); } } #box { overflow: hidden; animation: accordion-down var(--tw-animation-duration,var(--tw-duration,.2s))var(--tw-ease,ease-out)var(--tw-animation-delay,0s)var(--tw-animation-iteration-count,1)var(--tw-animation-direction,normal)var(--tw-animation-fill-mode,none) }</style></head><body><div id=box style=\"--radix-accordion-content-height: 80px\"><div style=\"height: 80px\"></div></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    let start = height(&mut doc, 0);
    let half = height(&mut doc, 100);
    let end = height(&mut doc, 600);
    let later = height(&mut doc, 2000);
    eprintln!("height at 0, 100, 600, 2000 ms: {start} {half} {end} {later}");
    assert!(start < 5.0, "{start}");
    assert!((later - 80.0).abs() < 0.5, "{later}");
}

/// Radix stops the opening animation of an accordion that starts open: it
/// writes `animation-name: none` once the element has been styled with it.
/// The animation is gone, and the element has its own height.
#[test]
fn an_animation_cancelled_by_animation_name_none_lets_go_of_the_value() {
    use serde_json::json;
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>@keyframes grow { from { height: 0; } to { height: var(--h, auto); } } .open { overflow: hidden; animation: grow .2s ease-out }</style></head><body><div id=app></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.apply(&[
        json!(["by", 1, "app"]),
        json!(["el", 2, "div"]),
        json!(["sa", 2, "id", "box"]),
        json!(["sa", 2, "class", "open"]),
        json!(["el", 3, "div"]),
        json!(["sa", 3, "style", "height: 80px"]),
        json!(["ap", 2, 3]),
        json!(["ap", 1, 2]),
    ]);
    let first = height(&mut doc, 0);
    doc.apply(&[json!([
        "sa",
        2,
        "style",
        "transition-duration:0s;animation-name:none"
    ])]);
    // The frame that cancels it still shows it (Stylo samples before it
    // cancels, as in Servo); the next one does not, and asks for that frame.
    let _cancelling = height(&mut doc, 16);
    assert!(doc.inner().is_animating(), "one more frame is asked for");
    let next = height(&mut doc, 32);
    let later = height(&mut doc, 2000);
    eprintln!("height at 0, 32, 2000 ms: {first} {next} {later}");
    assert!((next - 80.0).abs() < 0.5, "{next}");
    assert!((later - 80.0).abs() < 0.5, "{later}");
}

/// What Radix's `Presence` waits for to unmount a closing popover: the exit
/// animation's `animationend`, on the element, with its name.
#[cfg(feature = "js")]
#[test]
fn the_page_hears_an_animation_start_and_end() {
    use serde_json::json;
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>@keyframes exit { to { opacity: 0 } } .closing { width: 10px; height: 10px; animation: exit 50ms linear }</style></head><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.set_scripts(vec![
        "window.__rustx_react = { mount(name, container) { \
           const box = document.createElement('div'); container.appendChild(box); \
           const said = []; \
           for (const k of ['animationstart', 'animationend']) document.addEventListener(k, (e) => { said.push(k + ':' + e.animationName + ':' + (e.target === box)); container.setAttribute('data-log', said.join(' ')); }); \
           box.className = 'closing'; \
         }, unmount() {} };"
            .into(),
    ]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    doc.run_js();
    for ms in [0, 10, 30, 80, 120] {
        doc.inner_mut().resolve_frame(at(ms));
        doc.deliver_animation_events();
        doc.run_js();
    }
    let inner = doc.inner();
    let app = inner.get_element_by_id("app").unwrap();
    let log = inner
        .get_node(app)
        .unwrap()
        .attr(blitz_dom::LocalName::from("data-log"))
        .unwrap_or_default()
        .to_string();
    assert_eq!(log, "animationstart:exit:true animationend:exit:true");
}

/// A node taken out of the document while it animates, then put back, plays
/// its animation again (B-063: Radix's Select list stayed at `opacity: 0`).
#[test]
fn an_animation_restarts_when_its_node_comes_back() {
    use serde_json::json;
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>@keyframes enter { from { opacity: 0 } } #box { width: 10px; height: 10px; animation: enter 150ms linear }</style></head><body><div id=app></div></body></html>",
        Default::default(),
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.apply(&[
        json!(["by", 1, "app"]),
        json!(["el", 2, "div"]),
        json!(["sa", 2, "id", "box"]),
        json!(["ap", 1, 2]),
    ]);
    assert!(opacity(&mut doc, 0) < 0.1);
    doc.apply(&[json!(["dt", 2])]);
    doc.inner_mut().resolve_frame(at(20));
    doc.apply(&[json!(["ap", 1, 2])]);
    let back = opacity(&mut doc, 40);
    let later = opacity(&mut doc, 400);
    assert!(later > 0.95, "plays to the end: {back} then {later}");
}

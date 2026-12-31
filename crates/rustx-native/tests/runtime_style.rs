//! `rustx::style` while the window is open: a sheet the application sets
//! from Rust reaches the document at the next frame, with no JavaScript.

use blitz_dom::Document as _;
use rustx_dom::{AttributeValue, Element};

/// The zoom asked for and the sheets set are the process's: a frame of one
/// test took in what the other had just asked for. One test at a time.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn width_of(doc: &rustx_native::NativeDoc, id: &str) -> f32 {
    let inner = doc.inner();
    let node = inner.get_element_by_id(id).expect("the element");
    inner.get_node(node).unwrap().final_layout().size.width
}

#[test]
fn a_sheet_set_from_rust_applies_at_the_next_frame_and_goes_when_removed() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head></head><body style='margin:0'><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (400, 300),
        ..Default::default()
    });
    rustx_runtime::engine::ready(vec!["app".into()]);
    rustx_runtime::render::mount_app(
        || {
            Element::tag("div")
                .attribute("id", AttributeValue::Text("box".into()))
                .attribute(
                    "style",
                    AttributeValue::Text("width: 100px; height: 10px".into()),
                )
                .build()
        },
        "app",
    )
    .expect("mounted");
    let frame = |doc: &mut rustx_native::NativeDoc| {
        doc.poll(None);
        doc.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    };
    frame(&mut doc);
    assert_eq!(width_of(&doc, "box"), 100.0);

    rustx_runtime::style::set("sheet:test", "#box { width: 250px !important }");
    frame(&mut doc);
    assert_eq!(width_of(&doc, "box"), 250.0);

    rustx_runtime::style::set("sheet:test", "#box { width: 40px !important }");
    frame(&mut doc);
    assert_eq!(width_of(&doc, "box"), 40.0);

    rustx_runtime::style::remove("sheet:test");
    frame(&mut doc);
    assert_eq!(width_of(&doc, "box"), 100.0);
}

#[test]
fn set_zoom_draws_the_page_bigger_at_the_next_frame() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head></head><body style='margin:0'><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (400, 300),
        ..Default::default()
    });
    let before = doc.inner().viewport().zoom();
    rustx_runtime::window::set_zoom(2.0);
    doc.poll(None);
    assert_eq!(before, 1.0);
    assert_eq!(doc.inner().viewport().zoom(), 2.0);
    rustx_runtime::window::set_zoom(99.0);
    doc.poll(None);
    assert_eq!(doc.inner().viewport().zoom(), 4.0, "clamped");
}

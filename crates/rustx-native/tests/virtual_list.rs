//! `rustx_dom::virtual_list`: 100 000 rows mount only the rows in view, and
//! a wheel turn on the list (Blitz scrolls it, its `scroll` event reaches
//! `onScroll`) shows the rows at the new offset.

use blitz_dom::Document as _;
use rustx_dom::Element;

const ROWS: usize = 100_000;
const ROW: f64 = 20.0;

fn window() -> rustx_native::NativeDoc {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body style='margin:0'><div id=app></div></body></html>",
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
    doc
}

/// The mounted rows' texts, top to bottom.
fn mounted(doc: &rustx_native::NativeDoc) -> Vec<String> {
    let inner = doc.inner();
    let list = inner.get_element_by_id("rows").expect("the rows");
    inner
        .get_node(list)
        .unwrap()
        .children
        .iter()
        .filter_map(|c| inner.get_node(*c))
        .filter(|n| n.is_element())
        .map(|n| n.text_content())
        .collect()
}

fn resolve(doc: &mut rustx_native::NativeDoc) {
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
}

/// A wheel notch over the list. Blitz scrolls what the pointer is over:
/// the pointer moves there first.
fn wheel(doc: &mut rustx_native::NativeDoc, dy: f32) {
    use blitz_traits::events::{
        BlitzPointerEvent, BlitzPointerId, BlitzWheelDelta, BlitzWheelEvent, MouseEventButton,
        MouseEventButtons, PointerCoords, PointerDetails, UiEvent, UiEventData,
    };
    let (x, y) = (100.0, 100.0);
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(
        BlitzPointerEvent {
            id: BlitzPointerId::MOUSE,
            is_primary: true,
            coords: PointerCoords {
                page_x: x,
                page_y: y,
                screen_x: x,
                screen_y: y,
                client_x: x,
                client_y: y,
            },
            button: MouseEventButton::Main,
            buttons: MouseEventButtons::None,
            mods: keyboard_types::Modifiers::empty(),
            details: PointerDetails::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        },
    )));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::Wheel(BlitzWheelEvent {
        delta: BlitzWheelDelta::Pixels(0.0, -dy as f64),
        phase: Default::default(),
        source: Default::default(),
        coords: PointerCoords {
            page_x: x,
            page_y: y,
            screen_x: x,
            screen_y: y,
            client_x: x,
            client_y: y,
        },
        buttons: MouseEventButtons::None,
        mods: keyboard_types::Modifiers::empty(),
        element: Default::default(),
    })));
}

#[test]
fn a_hundred_thousand_rows_mount_the_rows_in_view_and_follow_the_scroll() {
    let mut doc = window();
    rustx_runtime::engine::ready(vec!["app".into()]);
    rustx_runtime::render::mount_app(
        || {
            let list = rustx_dom::virtual_list(ROWS, ROW, 200.0, |i| {
                Element::tag("div")
                    .child(Element::Text(format!("row {i}")))
                    .build()
            });
            // The inner box (the one that holds the rows) named, to read them.
            let Element::Tag(mut outer) = list else {
                panic!("a tag")
            };
            if let Some(Element::Tag(inner)) = outer.children.first_mut() {
                inner
                    .attributes
                    .push(("id".into(), rustx_dom::AttributeValue::Text("rows".into())));
            }
            Element::Tag(outer)
        },
        "app",
    )
    .expect("mounted");
    doc.apply_ops(&rustx_runtime::engine::take_typed_ops());
    resolve(&mut doc);

    // 200 px of 20 px rows: 11 reach the box, and 8 more below.
    let first = mounted(&doc);
    assert_eq!(first.len(), 19, "{first:?}");
    assert_eq!(first[0], "row 0");
    let inner = doc.inner();
    let rows = inner.get_element_by_id("rows").unwrap();
    let height = inner.get_node(rows).unwrap().final_layout().size.height;
    drop(inner);
    assert_eq!(
        height as f64,
        ROWS as f64 * ROW,
        "the scrollbar is the full list's"
    );

    // 2 000 px down: row 100 is the first in view.
    for _ in 0..20 {
        wheel(&mut doc, 100.0);
        resolve(&mut doc);
    }
    doc.poll(None);
    resolve(&mut doc);
    let now = mounted(&doc);
    assert!(now.len() <= 30, "{} rows mounted", now.len());
    assert_eq!(now[0], "row 92", "{now:?}");
    assert!(now.contains(&"row 100".to_string()));
    // Row 100 sits at the top of the box, where the scroll put it.
    let inner = doc.inner();
    let row = inner.get_element_by_id("rows").unwrap();
    let hundred = inner.get_node(row).unwrap().children[8];
    let top = inner.get_client_bounding_rect(hundred).unwrap().y;
    assert!(top.abs() < 1.0, "row 100 at y {top}");
}

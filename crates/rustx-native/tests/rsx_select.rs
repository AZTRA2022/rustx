//! A `<select>` written in `.rsx` (no script of the page): it shows the
//! chosen option and opens its list, as one made by the page's script does.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use rustx_dom::{AttributeValue, Element};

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

fn option(value: &str, label: &str) -> Element {
    Element::tag("option")
        .attribute("value", AttributeValue::Text(value.into()))
        .child(Element::Text(label.into()))
        .build()
}

fn shown(doc: &rustx_native::NativeDoc) -> Vec<String> {
    let inner = doc.inner();
    let select = inner.get_element_by_id("pick").expect("the select");
    inner
        .get_node(select)
        .unwrap()
        .children
        .iter()
        .filter_map(|c| inner.get_node(*c))
        .filter(|n| {
            n.attr(blitz_dom::LocalName::from("data-rustx-shown"))
                .is_some()
        })
        .map(|n| n.text_content())
        .collect()
}

#[test]
fn an_rsx_select_shows_its_chosen_option() {
    let mut doc = window();
    rustx_runtime::engine::ready(vec!["app".into()]);
    rustx_runtime::render::mount_app(
        || {
            Element::tag("select")
                .attribute("id", AttributeValue::Text("pick".into()))
                .child(option("a", "Alpha"))
                .child(option("b", "Beta"))
                .build()
        },
        "app",
    )
    .expect("mounted");
    doc.apply_ops(&rustx_runtime::engine::take_typed_ops());
    doc.run_js();
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    assert_eq!(shown(&doc), ["Alpha"]);
}

fn click(doc: &mut rustx_native::NativeDoc, x: f32, y: f32) {
    use blitz_traits::events::{
        BlitzPointerEvent, BlitzPointerId, MouseEventButton, MouseEventButtons, PointerCoords,
        PointerDetails, UiEvent, UiEventData,
    };
    for down in [true, false] {
        let e = BlitzPointerEvent {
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
            buttons: if down {
                MouseEventButtons::Primary
            } else {
                MouseEventButtons::None
            },
            mods: keyboard_types::Modifiers::empty(),
            details: PointerDetails::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        };
        doc.handle_ui_event(UiEvent::untimed(if down {
            UiEventData::PointerDown(e)
        } else {
            UiEventData::PointerUp(e)
        }));
        doc.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    }
}

fn rows(doc: &rustx_native::NativeDoc) -> Vec<(String, f32, f32)> {
    let inner = doc.inner();
    let Some(list) = inner
        .query_selector("[data-rustx-select-list]")
        .ok()
        .flatten()
    else {
        return Vec::new();
    };
    inner
        .get_node(list)
        .unwrap()
        .children
        .iter()
        .map(|row| {
            let r = inner.get_client_bounding_rect(*row).unwrap();
            let n = inner.get_node(*row).unwrap();
            (
                n.text_content(),
                (r.x + r.width / 2.0) as f32,
                (r.y + r.height / 2.0) as f32,
            )
        })
        .collect()
}

#[test]
fn an_rsx_select_opens_its_list_and_a_pick_reaches_on_change() {
    use std::{cell::RefCell, rc::Rc};
    let changed: Rc<RefCell<Vec<String>>> = Rc::default();
    let heard = Rc::clone(&changed);
    let mut doc = window();
    rustx_runtime::engine::ready(vec!["app".into()]);
    rustx_runtime::render::mount_app(
        move || {
            let heard = Rc::clone(&heard);
            Element::tag("select")
                .attribute("id", AttributeValue::Text("pick".into()))
                .attribute(
                    "style",
                    AttributeValue::Text("width:120px;height:24px".into()),
                )
                .handler(
                    "onChange",
                    rustx_dom::Handler::new(move |e: rustx_dom::Event| {
                        heard.borrow_mut().push(e.value)
                    }),
                )
                .child(option("a", "Alpha"))
                .child(option("b", "Beta"))
                .build()
        },
        "app",
    )
    .expect("mounted");
    doc.apply_ops(&rustx_runtime::engine::take_typed_ops());
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);

    click(&mut doc, 20.0, 10.0);
    let listed = rows(&doc);
    assert_eq!(
        listed.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["Alpha", "Beta"],
        "the list did not open"
    );
    let (_, x, y) = listed[1].clone();
    click(&mut doc, x, y);

    assert!(rows(&doc).is_empty(), "the list stayed open");
    assert_eq!(shown(&doc), ["Beta"]);
    assert_eq!(*changed.borrow(), ["b"]);
}

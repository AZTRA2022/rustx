//! A `contenteditable` written in `.rsx`, in a page with no script of its
//! own: the engine starts for it, a click places the caret, keys type.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use blitz_traits::events::{
    BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, KeyState, MouseEventButton,
    MouseEventButtons, PointerCoords, PointerDetails, UiEvent, UiEventData,
};
use keyboard_types::{Code, Key, Location, Modifiers, NamedKey};
use rustx_dom::{AttributeValue, Element};

fn frame(doc: &mut rustx_native::NativeDoc) {
    for _ in 0..3 {
        doc.poll(None);
        doc.run_js();
        doc.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    }
}

fn click(doc: &mut rustx_native::NativeDoc, x: f32, y: f32) {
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
            mods: Modifiers::empty(),
            details: PointerDetails::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        };
        doc.handle_ui_event(UiEvent::untimed(if down {
            UiEventData::PointerDown(e)
        } else {
            UiEventData::PointerUp(e)
        }));
        doc.run_js();
    }
}

fn key(doc: &mut rustx_native::NativeDoc, key: Key) {
    for state in [KeyState::Pressed, KeyState::Released] {
        let event = BlitzKeyEvent {
            key: key.clone(),
            code: Code::Unidentified,
            modifiers: Modifiers::empty(),
            location: Location::Standard,
            is_auto_repeating: false,
            is_composing: false,
            state,
            text: None,
        };
        doc.handle_ui_event(UiEvent::untimed(if state == KeyState::Pressed {
            UiEventData::KeyDown(event)
        } else {
            UiEventData::KeyUp(event)
        }));
        doc.run_js();
    }
}

#[test]
fn an_rsx_contenteditable_takes_typing() {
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
                .attribute("id", AttributeValue::Text("ed".into()))
                .attribute("contenteditable", AttributeValue::Text("true".into()))
                .attribute(
                    "style",
                    AttributeValue::Text(
                        "font: 16px sans-serif; width: 300px; height: 30px".into(),
                    ),
                )
                .child(Element::Text("hello".into()))
                .build()
        },
        "app",
    )
    .expect("mounted");
    frame(&mut doc);
    click(&mut doc, 150.0, 15.0);
    frame(&mut doc);
    key(&mut doc, Key::Named(NamedKey::End));
    key(&mut doc, Key::Character("X".into()));
    key(&mut doc, Key::Character("Y".into()));
    key(&mut doc, Key::Named(NamedKey::Backspace));
    frame(&mut doc);
    let inner = doc.inner();
    let ed = inner.get_element_by_id("ed").expect("the editor");
    assert_eq!(inner.get_node(ed).unwrap().text_content(), "helloX");
}

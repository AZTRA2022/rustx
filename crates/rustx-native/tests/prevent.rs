//! `.rsx` handlers run before the window acts on an event: one may prevent
//! what it would have done (`Event::prevent_default`), and a capture
//! listener (`onClickCapture`) hears the event before the target does.

use std::cell::RefCell;
use std::rc::Rc;

use blitz_dom::Document as _;
use blitz_traits::events::{
    BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, KeyState, MouseEventButton,
    MouseEventButtons, PointerCoords, PointerDetails, UiEvent, UiEventData,
};
use keyboard_types::{Code, Key, Location, Modifiers, NamedKey};
use rustx_dom::{AttributeValue, Element, Event, Handler};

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

/// Mount `page` and lay it out, as the first frame does.
fn mount(doc: &mut rustx_native::NativeDoc, page: impl Fn() -> Element + 'static) {
    rustx_runtime::engine::ready(vec!["app".into()]);
    rustx_runtime::render::mount_app(page, "app").expect("mounted");
    frame(doc);
}

fn frame(doc: &mut rustx_native::NativeDoc) {
    doc.apply(&rustx_runtime::engine::take_ops());
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
}

fn key(doc: &mut rustx_native::NativeDoc, key: Key, shift: bool) {
    for state in [KeyState::Pressed, KeyState::Released] {
        let text = match (&key, state) {
            (Key::Character(c), KeyState::Pressed) => Some(c.as_str().into()),
            (Key::Named(NamedKey::Enter), KeyState::Pressed) => Some("\r".into()),
            _ => None,
        };
        let event = BlitzKeyEvent {
            key: key.clone(),
            code: Code::Unidentified,
            modifiers: if shift {
                Modifiers::SHIFT
            } else {
                Modifiers::empty()
            },
            location: Location::Standard,
            is_auto_repeating: false,
            is_composing: false,
            state,
            text,
        };
        doc.handle_ui_event(UiEvent::untimed(if state == KeyState::Pressed {
            UiEventData::KeyDown(event)
        } else {
            UiEventData::KeyUp(event)
        }));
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
    }
}

fn typed(doc: &rustx_native::NativeDoc, id: &str) -> String {
    let inner = doc.inner();
    let node = inner.get_element_by_id(id).expect("the field");
    inner
        .get_node(node)
        .and_then(|n| n.element_data())
        .and_then(|el| el.text_input_data())
        .map(|t| t.editor.raw_text().to_string())
        .unwrap_or_default()
}

fn field(id: &'static str, on_key: impl Fn(Event) + 'static) -> Element {
    Element::tag("textarea")
        .attribute("id", AttributeValue::Text(id.into()))
        .attribute(
            "style",
            AttributeValue::Text("display:block;width:300px;height:100px".into()),
        )
        .handler("onKeyDown", Handler::new(on_key))
        .build()
}

#[test]
fn a_prevented_key_is_not_typed_and_the_others_are() {
    let mut doc = window();
    mount(&mut doc, || {
        // A chat box: Enter sends, Shift+Enter is a new line.
        field("chat", |event| {
            if event.key == "Enter" && !event.shift {
                event.prevent_default();
            }
        })
    });
    click(&mut doc, 20.0, 20.0);
    key(&mut doc, Key::Character("a".into()), false);
    key(&mut doc, Key::Named(NamedKey::Enter), false);
    key(&mut doc, Key::Character("b".into()), false);
    key(&mut doc, Key::Named(NamedKey::Enter), true);
    key(&mut doc, Key::Character("c".into()), false);

    assert_eq!(typed(&doc, "chat"), "ab\nc");
}

#[test]
fn capture_listeners_hear_the_event_from_the_root_down_before_the_target() {
    let heard: Rc<RefCell<Vec<String>>> = Rc::default();
    let mut doc = window();
    let log = Rc::clone(&heard);
    mount(&mut doc, move || {
        let say = |log: &Rc<RefCell<Vec<String>>>, what: &'static str| {
            let log = Rc::clone(log);
            Handler::new(move |event: Event| {
                log.borrow_mut().push(format!("{what}:{}", event.kind))
            })
        };
        Element::tag("div")
            .handler("onClickCapture", say(&log, "outer-capture"))
            .handler("onClick", say(&log, "outer"))
            .child(
                Element::tag("div")
                    .handler("onClickCapture", say(&log, "inner-capture"))
                    .child(
                        Element::tag("button")
                            .attribute(
                                "style",
                                AttributeValue::Text(
                                    "display:block;width:100px;height:40px".into(),
                                ),
                            )
                            .handler("onClick", say(&log, "button"))
                            .build(),
                    )
                    .build(),
            )
            .build()
    });
    click(&mut doc, 20.0, 20.0);

    assert_eq!(
        *heard.borrow(),
        [
            "outer-capture:click",
            "inner-capture:click",
            "button:click",
            "outer:click"
        ]
    );
}

#[test]
fn a_capture_listener_that_stops_the_event_keeps_it_from_the_target() {
    let heard: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let mut doc = window();
    let log = Rc::clone(&heard);
    mount(&mut doc, move || {
        let (outer, button) = (Rc::clone(&log), Rc::clone(&log));
        Element::tag("div")
            .handler(
                "onClickCapture",
                Handler::new(move |event: Event| {
                    event.stop_propagation();
                    outer.borrow_mut().push("outer-capture");
                }),
            )
            .child(
                Element::tag("button")
                    .attribute(
                        "style",
                        AttributeValue::Text("display:block;width:100px;height:40px".into()),
                    )
                    .handler(
                        "onClick",
                        Handler::new(move |_: Event| button.borrow_mut().push("button")),
                    )
                    .build(),
            )
            .build()
    });
    click(&mut doc, 20.0, 20.0);

    assert_eq!(*heard.borrow(), ["outer-capture"]);
}

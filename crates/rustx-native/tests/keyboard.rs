//! The keyboard with nothing focused, and the keys a focused control
//! answers: a key reaches the page's root, Tab starts from the top, Enter
//! and Space click a button, and `:focus-visible` follows the keyboard.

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

fn button(id: &'static str, log: &Rc<RefCell<Vec<String>>>) -> Element {
    let log = Rc::clone(log);
    Element::tag("button")
        .attribute("id", AttributeValue::Text(id.into()))
        .attribute(
            "style",
            AttributeValue::Text("display:block;width:100px;height:40px".into()),
        )
        .handler(
            "onClick",
            Handler::new(move |_: Event| log.borrow_mut().push(format!("click:{id}"))),
        )
        .build()
}

fn root(log: &Rc<RefCell<Vec<String>>>) -> Element {
    let keys = Rc::clone(log);
    Element::tag("div")
        .handler(
            "onKeyDown",
            Handler::new(move |e: Event| keys.borrow_mut().push(format!("key:{}", e.key))),
        )
        .child(button("first", log))
        .child(button("second", log))
        .build()
}

fn matches(doc: &rustx_native::NativeDoc, selector: &str) -> bool {
    doc.inner()
        .query_selector(selector)
        .ok()
        .flatten()
        .is_some()
}

#[test]
fn a_key_with_nothing_focused_reaches_the_pages_root() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let mut doc = window();
    let l = Rc::clone(&log);
    mount(&mut doc, move || root(&l));
    key(&mut doc, Key::Named(NamedKey::F5), false);
    assert_eq!(*log.borrow(), ["key:F5"]);
}

#[test]
fn tab_with_nothing_focused_focuses_the_first_control_and_enter_clicks_it() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let mut doc = window();
    let l = Rc::clone(&log);
    mount(&mut doc, move || root(&l));
    key(&mut doc, Key::Named(NamedKey::Tab), false);
    frame(&mut doc);
    assert!(
        matches(&doc, "#first:focus"),
        "Tab focuses the first button"
    );
    key(&mut doc, Key::Named(NamedKey::Enter), false);
    frame(&mut doc);
    key(&mut doc, Key::Named(NamedKey::Tab), false);
    key(&mut doc, Key::Character(" ".into()), false);
    frame(&mut doc);
    let clicks: Vec<String> = log
        .borrow()
        .iter()
        .filter(|l| l.starts_with("click"))
        .cloned()
        .collect();
    assert_eq!(clicks, ["click:first", "click:second"]);
}

#[test]
fn shift_tab_with_nothing_focused_focuses_the_last_control() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let mut doc = window();
    let l = Rc::clone(&log);
    mount(&mut doc, move || root(&l));
    key(&mut doc, Key::Named(NamedKey::Tab), true);
    frame(&mut doc);
    assert!(matches(&doc, "#second:focus"));
}

#[test]
fn focus_visible_after_the_keyboard_not_after_a_click() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let mut doc = window();
    let l = Rc::clone(&log);
    mount(&mut doc, move || root(&l));
    click(&mut doc, 20.0, 20.0);
    frame(&mut doc);
    assert!(matches(&doc, "#first:focus"), "a click focuses the button");
    assert!(
        !matches(&doc, "#first:focus-visible"),
        "no ring after a click"
    );
    key(&mut doc, Key::Named(NamedKey::Tab), false);
    frame(&mut doc);
    assert!(matches(&doc, "#second:focus-visible"), "a ring after Tab");
}

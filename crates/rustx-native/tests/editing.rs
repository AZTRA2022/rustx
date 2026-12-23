//! A `contenteditable`, edited in the native window (js/dom.js): the
//! selection, the caret placed from the layout, a key that types into the
//! text, and the MutationObserver records ProseMirror reads the change from.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent, UiEventData};
use keyboard_types::{Code, Key, Location, Modifiers, NamedKey};
use serde_json::json;

fn session(script: &str) -> rustx_native::NativeDoc {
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
    doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ {script} }}, unmount() {{}} }};"
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    doc.run_js();
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    doc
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

fn log(doc: &mut rustx_native::NativeDoc) -> String {
    doc.run_js();
    let inner = doc.inner();
    let app = inner.get_element_by_id("app").unwrap();
    inner
        .get_node(app)
        .unwrap()
        .attr(blitz_dom::LocalName::from("data-log"))
        .unwrap_or_default()
        .to_string()
}

const EDITOR: &str = "container.innerHTML = \"<div id=ed contenteditable style='font:16px sans-serif;width:300px'>hello</div>\"; \
    const ed = container.firstChild, text = ed.firstChild; \
    const said = []; const say = (w) => { said.push(w); container.setAttribute('data-log', said.join(' ')); }; \
    new MutationObserver((records) => say(records.map((r) => r.type).join(','))).observe(ed, { characterData: true, childList: true, subtree: true }); \
    ed.addEventListener('input', (e) => say(e.inputType + ':' + ed.textContent)); \
    ed.focus(); getSelection().collapse(text, 5);";

#[test]
fn a_key_types_into_the_text_and_an_observer_hears_it() {
    let mut doc = session(EDITOR);
    key(&mut doc, Key::Character("X".into()));
    key(&mut doc, Key::Named(NamedKey::ArrowLeft));
    key(&mut doc, Key::Named(NamedKey::Backspace));
    assert_eq!(
        log(&mut doc),
        "insertText:helloX characterData deleteContentBackward:hellX characterData"
    );
}

#[test]
fn the_caret_is_read_from_the_layout_and_found_under_a_point() {
    let mut doc = session(&format!(
        "{EDITOR} const start = getSelection().getRangeAt(0); \
         start.setStart(text, 0); start.collapse(true); \
         const end = document.createRange(); end.setStart(text, 5); end.collapse(true); \
         const a = start.getBoundingClientRect(), b = end.getBoundingClientRect(); \
         const under = document.caretRangeFromPoint(b.left - 1, b.top + b.height / 2); \
         say([a.left === 0, b.left > 20, a.height > 10, under && under.startContainer === text && under.startOffset].join(','));"
    ));
    assert_eq!(log(&mut doc), "true,true,true,5");
}

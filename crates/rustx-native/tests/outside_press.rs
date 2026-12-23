//! A press anywhere reaches `document`'s listeners — what Radix, floating-ui and
//! every popover use to close when the person clicks outside. Also under
//! `body { pointer-events: none }`, which Radix sets while a Select or a modal
//! menu is open: then the press lands on `<html>`, as in a browser.
#![cfg(feature = "js")]

use blitz_dom::Document as _;
use blitz_traits::events::{
    BlitzPointerEvent, BlitzPointerId, MouseEventButton, MouseEventButtons, PointerCoords,
    PointerDetails, UiEvent, UiEventData,
};
use keyboard_types::Modifiers;
use serde_json::json;

fn press(doc: &mut rustx_native::NativeDoc, x: f32, y: f32) {
    press_from(doc, (x, y), (x, y));
}

/// Down at `from`, up at `to`.
fn press_from(doc: &mut rustx_native::NativeDoc, from: (f32, f32), to: (f32, f32)) {
    for down in [true, false] {
        let (x, y) = if down { from } else { to };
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

const LISTEN: &str = "container.innerHTML = '<div id=pop style=\"position:fixed;left:200px;top:0;width:100px;height:100px;pointer-events:auto\">menu</div><p style=\"height:200px\">page</p>'; \
    const said = []; const say = (w) => { said.push(w); container.setAttribute('data-log', said.join(' ')); }; \
    document.addEventListener('pointerdown', (e) => say('down:' + (e.target === document.documentElement ? 'html' : e.target.id || e.target.localName)));";

#[test]
fn a_press_outside_reaches_the_document() {
    let mut doc = session(LISTEN);
    press(&mut doc, 20.0, 150.0);
    press(&mut doc, 250.0, 50.0);
    assert_eq!(log(&mut doc), "down:p down:pop");
}

#[test]
fn a_press_outside_reaches_the_document_when_the_body_takes_no_pointer() {
    let mut doc = session(&format!(
        "{LISTEN} document.body.style.pointerEvents = 'none';"
    ));
    press(&mut doc, 20.0, 150.0);
    press(&mut doc, 250.0, 50.0);
    assert_eq!(log(&mut doc), "down:html down:pop");
}

#[test]
fn a_custom_event_sent_to_the_pressed_node_reaches_its_listener() {
    // Radix's DismissableLayer: on the outside press, a listener for its own event
    // on the target, once, then that event dispatched on the target.
    let mut doc = session(&format!(
        "{LISTEN} document.body.style.pointerEvents = 'none'; \
         document.addEventListener('pointerdown', (e) => {{ \
           const t = e.target; \
           t.addEventListener('dismissableLayer.pointerDownOutside', (c) => say('outside:' + (c.detail.originalEvent === e)), {{ once: true }}); \
           t.dispatchEvent(new CustomEvent('dismissableLayer.pointerDownOutside', {{ bubbles: false, cancelable: true, detail: {{ originalEvent: e }} }})); \
         }});"
    ));
    press(&mut doc, 20.0, 150.0);
    press(&mut doc, 20.0, 150.0);
    assert_eq!(
        log(&mut doc),
        "down:html outside:true down:html outside:true"
    );
}

/// A click on a submit button submits its form, as in a browser (B-069: a
/// shadcn `Button type="submit"` in a form did nothing); `type="button"`
/// does not, and a click whose default was prevented does not.
#[test]
fn a_click_on_a_submit_button_submits_its_form() {
    let mut doc = session(
        "container.innerHTML = '<form id=f><button id=go style=\"display:block;width:100px;height:40px\">Go</button><button id=no type=button style=\"display:block;width:100px;height:40px\">No</button><button id=stop style=\"display:block;width:100px;height:40px\">Stop</button></form>'; \
         const said = []; const say = (w) => { said.push(w); container.setAttribute('data-log', said.join(' ')); }; \
         document.getElementById('f').addEventListener('submit', (e) => { say('submit:' + (e.submitter && e.submitter.id)); e.preventDefault(); }); \
         document.getElementById('stop').addEventListener('click', (e) => e.preventDefault());",
    );
    press(&mut doc, 20.0, 20.0);
    press(&mut doc, 20.0, 60.0);
    press(&mut doc, 20.0, 100.0);
    assert_eq!(log(&mut doc), "submit:go");
}

/// A click goes to the nearest common ancestor of where the press went down
/// and where it came up, as in a browser: Radix's Select opens under the
/// pointer, and the release on its item must not pick it.
#[test]
fn a_click_goes_to_the_common_ancestor_of_down_and_up() {
    let mut doc = session(
        "container.innerHTML = '<div id=box><p id=a style=\"height:40px;margin:0\">a</p><p id=b style=\"height:40px;margin:0\">b</p></div>'; \
         const said = []; const say = (w) => { said.push(w); container.setAttribute('data-log', said.join(' ')); }; \
         document.addEventListener('click', (e) => say('click:' + e.target.id));",
    );
    press_from(&mut doc, (20.0, 20.0), (20.0, 60.0));
    press(&mut doc, 20.0, 60.0);
    assert_eq!(log(&mut doc), "click:box click:b");
}

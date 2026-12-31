//! Input from the window, to the handlers the page listens with.
//!
//! Blitz runs the default actions (focus, text editing, scrolling, hover);
//! for every node on the event's path that the page listens on, the short
//! record the webview's interpreter would have sent is queued and handed to
//! the runtime once Blitz is done.

use std::collections::{HashMap, HashSet};

use blitz_dom::{Document, EventDriver, EventHandler, NodeId};
use blitz_traits::events::{DomEvent, DomEventData, EventState, UiEvent};
use keyboard_types::Modifiers;
use serde_json::{Value as Json, json};

use crate::apply::{Fired, NativeDoc};

struct Collect<'a> {
    rids: &'a HashMap<NodeId, u64>,
    js_types: &'a HashSet<String>,
    adopted: &'a HashSet<u64>,
    js_out: &'a mut Vec<(u64, String, Json)>,
    seqs: &'a mut HashMap<NodeId, u64>,
    last_seq: &'a mut u64,
    listening: &'a HashSet<(u64, String)>,
    out: &'a mut Vec<Fired>,
    /// The bursts waiting for the frame, sent before anything that
    /// happened after them.
    bursts: &'a mut Vec<Fired>,
    /// Whether the handlers run inside the dispatch, before the window's
    /// default action, so that one may prevent it. Off in tests that read
    /// what was collected.
    run: bool,
    /// Presses, clicks and Escape, for the list of a runtime `<select>`.
    gestures: &'a mut Vec<crate::select::Gesture>,
}

impl EventHandler for Collect<'_> {
    fn handle_event(
        &mut self,
        chain: &[NodeId],
        event: &mut DomEvent,
        doc: &mut dyn Document,
        state: &mut EventState,
    ) {
        let name = event.name();
        let gesture = match &event.data {
            DomEventData::MouseDown(_) => Some(crate::select::Gesture::Press(event.target)),
            DomEventData::Click(_) => Some(crate::select::Gesture::Click(event.target)),
            DomEventData::KeyDown(key)
                if key.key == keyboard_types::Key::Named(keyboard_types::NamedKey::Escape) =>
            {
                Some(crate::select::Gesture::Escape)
            }
            _ => None,
        };
        // The page's JavaScript: the nearest node it knows gets the event,
        // and its DOM runs capture and bubbling itself.
        if self.js_types.contains(name) {
            let known = chain.iter().find_map(|n| {
                let id = *self.rids.get(n)?;
                (id >= crate::apply::JS_BASE || self.adopted.contains(&id)).then_some((*n, id))
            });
            if let Some((node, id)) = known {
                let rec = record(&doc.inner(), event, node);
                self.js_out.push((id, name.to_string(), rec));
            }
        }
        // Blitz toggles a checkbox or radio and reports only `input`; the
        // browser also fires `change` then, which `onChange` listens for.
        let names: &[&str] = if name == "input" && toggles(&doc.inner(), event.target) {
            &["input", "change"]
        } else {
            &[name]
        };
        // Per kind: the capture listeners from the root down
        // (`onClickCapture`), then the others from the target up.
        let (rids, listening) = (self.rids, self.listening);
        let mut wanted: Vec<(NodeId, u64, String)> = Vec::new();
        // One key, refilled per node: a pointer move walks the whole chain.
        let mut key = (0u64, String::new());
        for kind in names {
            let capture = format!("{kind}capture");
            for (n, kind) in chain
                .iter()
                .rev()
                .map(|n| (n, capture.as_str()))
                .chain(chain.iter().map(|n| (n, *kind)))
            {
                let Some(id) = rids.get(n) else { continue };
                key.0 = *id;
                key.1.clear();
                key.1.push_str(kind);
                if listening.contains(&key) {
                    wanted.push((*n, *id, kind.to_string()));
                }
            }
        }
        if wanted.is_empty() {
            self.gestures.extend(gesture);
            return;
        }
        // A field's input gets the next number; what the page writes back
        // to it carries that number (see `sp`).
        let seq = if name == "input" {
            *self.last_seq += 1;
            self.seqs.insert(event.target, *self.last_seq);
            *self.last_seq
        } else {
            0
        };
        let doc = doc.inner();
        // Each kind is its own dispatch: stopping `input` leaves `change`.
        let dispatches: Vec<u64> = names
            .iter()
            .map(|_| crate::apply::next_dispatch())
            .collect();
        for (node, id, kind) in wanted {
            let heard = rustx_runtime::engine::heard_as(&kind);
            let at = names.iter().position(|n| *n == heard).unwrap_or(0);
            let (seq, dispatch) = (if heard == "input" { seq } else { 0 }, dispatches[at]);
            let mut record = record(&doc, event, node);
            record["kind"] = json!(heard);
            self.out.push(Fired {
                node: id,
                name: kind,
                record,
                seq,
                dispatch,
            });
        }
        drop(doc);
        // The handlers run now, before Blitz acts on the event, so that one
        // of them can stop it acting. A burst waits for the frame, as it
        // always has: it has nothing left to prevent by then.
        if self.run && !BURSTS.contains(&name) {
            let now = route_into(self.bursts, std::mem::take(self.out));
            if send(now) && event.cancelable {
                state.prevent_default();
            }
        }
        if !state.is_cancelled() {
            self.gestures.extend(gesture);
        }
    }
}

/// Whether `node` is a checkbox or radio, whose click is also a `change`.
fn toggles(doc: &blitz_dom::BaseDocument, node: NodeId) -> bool {
    doc.get_node(node)
        .and_then(|n| n.element_data())
        .is_some_and(|el| {
            el.name.local == blitz_dom::local_name!("input")
                && matches!(
                    el.attr(blitz_dom::local_name!("type")),
                    Some("checkbox" | "radio")
                )
        })
}

fn mods_json(m: Modifiers) -> (bool, bool, bool, bool) {
    (
        m.contains(Modifiers::SHIFT),
        m.contains(Modifiers::CONTROL),
        m.contains(Modifiers::ALT),
        m.contains(Modifiers::META),
    )
}

/// The interpreter's `record(kind, event)`, from Blitz's event.
fn record(doc: &blitz_dom::BaseDocument, event: &DomEvent, current: NodeId) -> Json {
    let attr = |n: NodeId, a: blitz_dom::LocalName| {
        doc.get_node(n)
            .and_then(|n| n.attr(a))
            .unwrap_or("")
            .to_string()
    };
    let rect = doc.get_client_bounding_rect(current);
    let (mut x, mut y, mut button, mut dx, mut dy, mut key) =
        (0.0f64, 0.0f64, 0u8, 0.0f64, 0.0f64, String::new());
    let mut mods = Modifiers::default();
    let mut value = crate::apply::field_value(doc, event.target).unwrap_or_default();
    let mut drag = None;
    let mut numbers = Vec::new();
    match &event.data {
        DomEventData::Click(p)
        | DomEventData::DoubleClick(p)
        | DomEventData::ContextMenu(p)
        | DomEventData::MouseDown(p)
        | DomEventData::MouseUp(p)
        | DomEventData::MouseMove(p)
        | DomEventData::PointerDown(p)
        | DomEventData::PointerUp(p)
        | DomEventData::PointerMove(p)
        | DomEventData::MouseEnter(p)
        | DomEventData::MouseLeave(p)
        | DomEventData::PointerEnter(p)
        | DomEventData::PointerLeave(p) => {
            (x, y, button, mods) = (
                p.coords.client_x as f64,
                p.coords.client_y as f64,
                p.button as u8,
                p.mods,
            );
        }
        DomEventData::Wheel(w) => {
            (x, y, mods) = (w.coords.client_x as f64, w.coords.client_y as f64, w.mods);
            if let blitz_traits::events::BlitzWheelDelta::Pixels(px, py) = w.delta {
                (dx, dy) = (-px, -py);
            }
        }
        DomEventData::KeyDown(k) | DomEventData::KeyUp(k) | DomEventData::KeyPress(k) => {
            key = k.key.to_string();
            mods = k.modifiers;
        }
        DomEventData::Input(i) => value = i.value.clone(),
        // `Event::scroll_top` reads it there.
        DomEventData::Scroll(s) => numbers = vec![s.scroll_top, s.scroll_left],
        DomEventData::DragEnter(d)
        | DomEventData::DragOver(d)
        | DomEventData::DragLeave(d)
        | DomEventData::Drop(d) => {
            (x, y, button, mods) = (
                d.coords.client_x as f64,
                d.coords.client_y as f64,
                d.button as u8,
                d.mods,
            );
            drag = Some(drag_record(&d.data_transfer()));
        }
        _ => {}
    }
    let (shift, control, alt, meta) = mods_json(mods);
    let (left, top, width, height) =
        rect.map_or((0.0, 0.0, 0.0, 0.0), |r| (r.x, r.y, r.width, r.height));
    json!({
        "kind": event.name(),
        "x": x, "y": y,
        "local_x": x - left, "local_y": y - top,
        "width": width, "height": height,
        "button": button,
        "delta_x": dx, "delta_y": dy,
        "current_id": attr(current, blitz_dom::local_name!("id")),
        "value": value,
        "id": attr(event.target, blitz_dom::local_name!("id")),
        "key": key,
        "checked": crate::apply::field_checked(doc, event.target),
        "shift": shift, "control": control, "alt": alt, "meta": meta,
        "drag": drag,
        "numbers": numbers,
    })
}

/// What a drag from another application carries, as the page's
/// `DataTransfer` shows it: its types, its strings once they may be read,
/// and its files (path, name, size), which the page may then read
/// (`DROPPED`, `read_dropped`).
fn drag_record(data: &blitz_traits::events::BlitzDataTransfer) -> Json {
    let types = data.types();
    let strings: serde_json::Map<String, Json> = types
        .iter()
        .filter(|t| *t != "Files")
        .filter_map(|t| Some((t.clone(), Json::from(data.get_data(t)?))))
        .collect();
    let files: Vec<Json> = data.files().map(given_file).collect();
    json!({
        "types": types,
        "strings": strings,
        "files": files,
        "dropEffect": data.drop_effect().as_str(),
        "effectAllowed": data.effect_allowed_str(),
    })
}

/// A file the person gave the page (dropped on the window, or chosen in a
/// file dialog): from now on the page may read it (`read_dropped`).
pub(crate) fn given_file(p: &std::path::Path) -> Json {
    DROPPED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(p.to_path_buf());
    let about = std::fs::metadata(p);
    let size = about.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = about
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_millis() as f64);
    json!({
        "path": p.to_string_lossy(),
        "name": p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        "size": size,
        "modified": modified,
    })
}

/// The extensions an `accept` attribute lets through: `.png`, `image/png`
/// and `image/*`. Empty: every file.
#[cfg_attr(not(feature = "js"), allow(dead_code))]
pub(crate) fn accepted_extensions(accept: &str) -> Vec<String> {
    const IMAGES: [&str; 9] = [
        "png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "bmp", "ico",
    ];
    let mut out = Vec::new();
    for part in accept.split(',').map(|p| p.trim().to_ascii_lowercase()) {
        if let Some(ext) = part.strip_prefix('.') {
            out.push(ext.to_string());
        } else if part == "image/*" {
            out.extend(IMAGES.iter().map(|e| e.to_string()));
        } else if let Some(sub) = part.strip_prefix("image/") {
            out.push(if sub == "jpeg" {
                "jpg".into()
            } else if sub == "svg+xml" {
                "svg".into()
            } else {
                sub.to_string()
            });
        } else {
            // `video/*`, a MIME type with no known extension: refuse nothing.
            return Vec::new();
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The files dropped on the window: the only ones a page may read through
/// its `File` objects, as in a browser.
pub(crate) static DROPPED: std::sync::Mutex<std::collections::BTreeSet<std::path::PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// The bytes of a file the person dropped on the window, or None for any
/// other path.
#[cfg_attr(not(feature = "js"), allow(dead_code))]
pub(crate) fn read_dropped(path: &str) -> Option<Vec<u8>> {
    let path = std::path::PathBuf::from(path);
    if !DROPPED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&path)
    {
        return None;
    }
    std::fs::read(path).ok()
}

pub(crate) fn handle(doc: &mut NativeDoc, event: UiEvent) {
    // Files dropped from another application: `rustx::dropped` gets their
    // paths, as with the webview, whether or not the page takes the drop.
    let dropped: Vec<std::path::PathBuf> = match &event.data {
        blitz_traits::events::UiEventData::Drop(d) => {
            let mut data = d.data_transfer_mut();
            data.set_mode(blitz_traits::events::BlitzDragDataStoreMode::ReadOnly);
            data.files().map(std::path::Path::to_path_buf).collect()
        }
        _ => Vec::new(),
    };
    let NativeDoc {
        html,
        rids,
        listening,
        fired,
        seqs,
        last_seq,
        js_types,
        adopted,
        js_fired,
        bursts,
        gestures,
        ..
    } = doc;
    {
        let mut inner = html.inner_mut();
        // A key with nothing focused goes to the page's root element (the
        // first element in `#app`), so an `onKeyDown` there hears it.
        if matches!(
            event.data,
            blitz_traits::events::UiEventData::KeyDown(_)
                | blitz_traits::events::UiEventData::KeyUp(_)
        ) && inner.focus_node().is_none()
        {
            let root = page_root(&inner);
            inner.set_key_fallback(root);
        }
        let collect = Collect {
            rids,
            js_types,
            adopted,
            js_out: js_fired,
            seqs,
            last_seq,
            listening,
            out: fired,
            bursts,
            run: true,
            gestures,
        };
        EventDriver::new(&mut *inner, collect).handle_ui_event(event);
    }
    if !dropped.is_empty() {
        rustx_runtime::dropped::landed(dropped);
    }
    let gestures = std::mem::take(&mut doc.gestures);
    if !gestures.is_empty() {
        doc.select_gestures(gestures);
    }
    deliver(doc);
}

/// The page's root element: the first element child of `#app`.
fn page_root(doc: &blitz_dom::BaseDocument) -> Option<NodeId> {
    let app = doc.query_selector("#app").ok().flatten()?;
    doc.get_node(app)?
        .children
        .iter()
        .copied()
        .find(|c| doc.get_node(*c).is_some_and(|n| n.is_element()))
}

/// Hand what happened to the runtime (its handlers run now, on this thread),
/// and to the page's JavaScript.
pub(crate) fn deliver(doc: &mut NativeDoc) {
    // A pointer moving sends hundreds of events a second: the page's
    // JavaScript gets the latest of each at the next frame, not one run
    // per event. Anything else runs it now, moves included, in order.
    if doc.js_fired.iter().all(|(_, kind, _)| is_move(kind)) {
        coalesce_moves(&mut doc.js_fired);
        if !doc.js_fired.is_empty() {
            rustx_runtime::host::wake();
        }
    } else {
        coalesce_moves(&mut doc.js_fired);
        doc.run_js();
    }
    let fired = std::mem::take(&mut doc.fired);
    let now = route(doc, fired);
    send(now);
}

/// Kinds that fire faster than a page can render: as the webview's
/// interpreter does, one per frame reaches the `.rsx` handlers, the last,
/// with the turns of a wheel added up.
const BURSTS: [&str; 7] = [
    "mousemove",
    "pointermove",
    "wheel",
    "scroll",
    "drag",
    "dragover",
    "touchmove",
];

/// What must reach the runtime now, in order: a burst waits for the frame
/// (`take_bursts`), and anything else first sends the bursts waiting, since
/// they happened before it.
pub(crate) fn route(doc: &mut NativeDoc, fired: Vec<Fired>) -> Vec<Fired> {
    route_into(&mut doc.bursts, fired)
}

fn route_into(bursts: &mut Vec<Fired>, fired: Vec<Fired>) -> Vec<Fired> {
    let mut now = Vec::new();
    for mut f in fired {
        if BURSTS.contains(&f.name.as_str()) {
            if let Some(before) = bursts
                .iter_mut()
                .find(|b| b.node == f.node && b.name == f.name)
            {
                if f.name == "wheel" {
                    for axis in ["delta_x", "delta_y"] {
                        let sum = f.record[axis].as_f64().unwrap_or(0.0)
                            + before.record[axis].as_f64().unwrap_or(0.0);
                        f.record[axis] = Json::from(sum);
                    }
                }
                *before = f;
            } else {
                bursts.push(f);
            }
            rustx_runtime::host::wake();
            continue;
        }
        now.append(bursts);
        now.push(f);
    }
    now
}

/// The bursts held for this frame.
pub(crate) fn take_bursts(doc: &mut NativeDoc) -> Vec<Fired> {
    std::mem::take(&mut doc.bursts)
}

/// Hand events to the runtime: their handlers run now, on this thread.
/// A handler that stopped its event: the same event's handlers further on
/// (capture listeners root first, then the others target first) do not run.
///
/// Returns whether a handler of an event that is not a burst prevented its
/// default action.
pub(crate) fn send(fired: Vec<Fired>) -> bool {
    let mut stopped = None;
    let mut prevented = false;
    let _ = rustx_runtime::engine::take_prevented();
    for f in fired {
        if stopped == Some(f.dispatch) {
            continue;
        }
        let Ok(value) = rustx_runtime::protocol::json_to_value(&f.record, 0) else {
            continue;
        };
        if rustx_runtime::engine::deliver(f.node, &f.name, &value, f.seq) {
            stopped = Some(f.dispatch);
        }
        let burst = BURSTS.contains(&rustx_runtime::engine::heard_as(&f.name));
        prevented |= rustx_runtime::engine::take_prevented() && !burst;
    }
    prevented
}

fn is_move(kind: &str) -> bool {
    matches!(
        kind,
        "mousemove" | "pointermove" | "pointerrawupdate" | "touchmove" | "dragover"
    )
}

/// Only the last of each move for the same target is kept: a page reads
/// where the pointer is, not every place it went through.
fn coalesce_moves(events: &mut Vec<(u64, String, Json)>) {
    if events.len() < 2 {
        return;
    }
    let mut seen = HashSet::new();
    let mut keep: Vec<bool> = vec![true; events.len()];
    for (i, (target, kind, _)) in events.iter().enumerate().rev() {
        if is_move(kind) && !seen.insert((*target, kind.clone())) {
            keep[i] = false;
        }
    }
    let mut i = 0;
    events.retain(|_| {
        i += 1;
        keep[i - 1]
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_traits::{events::EventDispatchSource, time::Timestamp};
    use serde_json::json;

    #[test]
    fn a_click_on_a_listened_child_reaches_the_runtime_with_the_interpreters_record() {
        let html = blitz_html::HtmlDocument::from_html(
            "<html><body><div id=app></div></body></html>",
            Default::default(),
        );
        let mut doc = NativeDoc::new(html);
        doc.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "button"]),
            json!(["sa", 2, "id", "go"]),
            json!(["tx", 3, "+1"]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
            json!(["on", 1, "click"]),
        ]);
        assert_eq!(doc.element_ids(), ["app", "go"]);
        let button = doc.ids[&2];
        let data = doc
            .html
            .inner()
            .get_node(button)
            .unwrap()
            .synthetic_click_event_data(Modifiers::SHIFT);
        let event = DomEvent::new(
            button,
            DomEventData::Click(data),
            EventDispatchSource::UserAgent,
            Timestamp::ZERO,
        );
        {
            let NativeDoc {
                html,
                rids,
                listening,
                fired,
                seqs,
                last_seq,
                js_types,
                adopted,
                js_fired,
                bursts,
                gestures,
                ..
            } = &mut doc;
            let mut inner = html.inner_mut();
            EventDriver::new(
                &mut *inner,
                Collect {
                    rids,
                    js_types,
                    adopted,
                    js_out: js_fired,
                    seqs,
                    last_seq,
                    listening,
                    out: fired,
                    bursts,
                    run: false,
                    gestures,
                },
            )
            .handle_dom_event(event);
        }
        assert_eq!(doc.fired.len(), 1, "bubbled to the listener on #app only");
        let f = &doc.fired[0];
        assert_eq!((f.node, f.name.as_str()), (1, "click"));
        assert_eq!(f.record["id"], "go");
        assert_eq!(f.record["current_id"], "app");
        assert_eq!(f.record["shift"], true);
        assert!(rustx_runtime::protocol::json_to_value(&f.record, 0).is_ok());
    }

    #[test]
    fn a_scripts_event_reaches_the_rsx_handlers_and_wheel_turns_wait_for_the_frame() {
        let html = blitz_html::HtmlDocument::from_html(
            "<html><body><div id=app></div></body></html>",
            Default::default(),
        );
        let mut doc = NativeDoc::new(html);
        doc.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "input"]),
            json!(["sa", 2, "id", "typed"]),
            json!(["ap", 1, 2]),
            json!(["on", 1, "input"]),
            json!(["on", 1, "wheel"]),
            json!(["sp", 2, "value", "/a/clip.mp4", u64::MAX]),
        ]);
        let field = doc.ids[&2];
        // Bubbles to the listener on #app, with the field's value.
        doc.fire_from_script(field, "input", true, json!({}));
        assert_eq!(doc.fired.len(), 1);
        assert_eq!(doc.fired[0].node, 1);
        assert_eq!(doc.fired[0].record["value"], "/a/clip.mp4");
        assert_eq!(
            (
                doc.fired[0].record["id"].as_str(),
                doc.fired[0].record["current_id"].as_str()
            ),
            (Some("typed"), Some("app"))
        );
        assert!(doc.fired[0].seq > 0, "an input is numbered");
        doc.fired.clear();
        // Three turns: held, added up, sent before the next other event.
        for _ in 0..3 {
            doc.fire_from_script(field, "wheel", true, json!({ "delta_y": -100.0 }));
            let fired = std::mem::take(&mut doc.fired);
            assert!(route(&mut doc, fired).is_empty());
        }
        doc.fire_from_script(field, "input", true, json!({}));
        let fired = std::mem::take(&mut doc.fired);
        let now = route(&mut doc, fired);
        assert_eq!(
            now.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            ["wheel", "input"]
        );
        assert_eq!(now[0].record["delta_y"], -300.0);
        assert!(take_bursts(&mut doc).is_empty());
    }

    #[test]
    fn toggling_a_checkbox_also_fires_change() {
        let html = blitz_html::HtmlDocument::from_html(
            "<html><body><div id=app></div></body></html>",
            Default::default(),
        );
        let mut doc = NativeDoc::new(html);
        doc.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "input"]),
            json!(["sa", 2, "type", "checkbox"]),
            json!(["ap", 1, 2]),
            json!(["on", 2, "change"]),
        ]);
        let field = doc.ids[&2];
        let event = DomEvent::new(
            field,
            DomEventData::Input(blitz_traits::events::BlitzInputEvent {
                value: "true".into(),
            }),
            EventDispatchSource::UserAgent,
            Timestamp::ZERO,
        );
        {
            let NativeDoc {
                html,
                rids,
                listening,
                fired,
                seqs,
                last_seq,
                js_types,
                adopted,
                js_fired,
                bursts,
                gestures,
                ..
            } = &mut doc;
            let mut inner = html.inner_mut();
            EventDriver::new(
                &mut *inner,
                Collect {
                    rids,
                    js_types,
                    adopted,
                    js_out: js_fired,
                    seqs,
                    last_seq,
                    listening,
                    out: fired,
                    bursts,
                    run: false,
                    gestures,
                },
            )
            .handle_dom_event(event);
        }
        let names: Vec<_> = doc.fired.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["change"]);
        assert_eq!(doc.fired[0].record["kind"], "change");
        assert_eq!(doc.fired[0].seq, 0, "only an input is numbered");
    }

    #[test]
    fn a_stale_value_does_not_overwrite_what_is_typed() {
        let html = blitz_html::HtmlDocument::from_html(
            "<html><body><div id=app></div></body></html>",
            Default::default(),
        );
        let mut doc = NativeDoc::new(html);
        doc.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "input"]),
            json!(["ap", 1, 2]),
            json!(["sp", 2, "value", "ab", 0]),
        ]);
        let field = doc.ids[&2];
        assert_eq!(
            crate::apply::field_value(&doc.html.inner(), field).as_deref(),
            Some("ab")
        );
        doc.seqs.insert(field, 5);
        doc.apply(&[json!(["sp", 2, "value", "old", 4])]);
        assert_eq!(
            crate::apply::field_value(&doc.html.inner(), field).as_deref(),
            Some("ab")
        );
        doc.apply(&[json!(["sp", 2, "value", "new", 5])]);
        assert_eq!(
            crate::apply::field_value(&doc.html.inner(), field).as_deref(),
            Some("new")
        );
    }

    #[test]
    fn a_textarea_shows_the_value_set_before_its_editor_exists() {
        let html = blitz_html::HtmlDocument::from_html(
            "<html><body><div id=app></div></body></html>",
            Default::default(),
        );
        let mut doc = NativeDoc::new(html);
        doc.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "textarea"]),
            json!(["sp", 2, "value", "first line\nsecond", 0]),
            json!(["ap", 1, 2]),
        ]);
        doc.html
            .inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::from_duration(
                std::time::Duration::ZERO,
            ));
        let field = doc.ids[&2];
        assert_eq!(
            crate::apply::field_value(&doc.html.inner(), field).as_deref(),
            Some("first line\nsecond")
        );
    }

    #[test]
    fn removing_a_node_forgets_it_and_its_listeners() {
        let html = blitz_html::HtmlDocument::from_html(
            "<html><body><div id=app></div></body></html>",
            Default::default(),
        );
        let mut doc = NativeDoc::new(html);
        doc.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "p"]),
            json!(["ap", 1, 2]),
            json!(["on", 2, "click"]),
            json!(["rm", 2]),
        ]);
        assert!(!doc.ids.contains_key(&2) && doc.listening.is_empty());
        assert_eq!(doc.apply(&[json!(["st", 1, "hi"])]), 1);
        assert_eq!(
            doc.html
                .inner()
                .get_node(doc.ids[&1])
                .unwrap()
                .text_content(),
            "hi"
        );
    }
}

#[cfg(test)]
mod accept_tests {
    use super::accepted_extensions;

    #[test]
    fn an_accept_attribute_becomes_the_dialogs_extensions() {
        assert!(accepted_extensions("image/*").contains(&"png".to_string()));
        assert_eq!(accepted_extensions(".pdf, image/jpeg"), vec!["jpg", "pdf"]);
        assert!(accepted_extensions("video/*").is_empty());
        assert!(accepted_extensions("").is_empty());
    }
}

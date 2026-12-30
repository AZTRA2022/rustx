//! The page's commands, applied to a Blitz document.

use std::collections::{HashMap, HashSet};

use blitz_dom::{
    DocGuard, DocGuardMut, Document, DocumentMutator, LocalName, Namespace, NodeId, QualName, ns,
};
use blitz_html::HtmlDocument;
use rustx_runtime::{Op, Property};
use serde_json::Value as Json;

pub(crate) struct Fired {
    pub node: u64,
    pub name: String,
    pub record: Json,
    /// The field's input number (`input` events only), as the interpreter counts them.
    pub seq: u64,
    /// Which dispatch this is part of: the handlers of one event, target
    /// first. Once one stops it, the rest of the same dispatch are skipped.
    pub dispatch: u64,
}

/// A number for each event dispatched to `.rsx` handlers.
pub(crate) fn next_dispatch() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A page in Blitz's document, driven by the runtime's commands (`apply`):
/// the native engine's DOM, with the listeners and fields it keeps.
pub struct NativeDoc {
    pub(crate) html: HtmlDocument,
    /// rustx node ids to Blitz node ids, and back.
    pub(crate) ids: HashMap<u64, NodeId>,
    pub(crate) rids: HashMap<NodeId, u64>,
    /// (rustx id, event kind) somebody listens to.
    pub(crate) listening: HashSet<(u64, String)>,
    /// Events the last input produced, for the runtime.
    pub(crate) fired: Vec<Fired>,
    /// Pointer moves and wheel turns for the `.rsx`, held until the next
    /// frame (`events::route`).
    pub(crate) bursts: Vec<Fired>,
    /// Input number of each field (Blitz node), and the last one handed out.
    pub(crate) seqs: HashMap<NodeId, u64>,
    pub(crate) last_seq: u64,
    /// The page's `<title>` as last given to the window.
    title: Option<String>,
    /// Event kinds the page's JavaScript listens to, anywhere.
    pub(crate) js_types: HashSet<String>,
    /// Containers React got and page nodes JS names (ids it knows).
    pub(crate) adopted: HashSet<u64>,
    /// The runtime's `<select>`s whose option on show may have changed
    /// in this batch of commands (`mark_selects`).
    selects: HashSet<NodeId>,
    /// The list a runtime `<select>` opened (`select.rs`).
    pub(crate) open_list: Option<crate::select::OpenList>,
    /// Presses, clicks and Escape seen during a dispatch, for that list.
    pub(crate) gestures: Vec<crate::select::Gesture>,
    next_adopted: u64,
    /// The version of `rustx::style`'s sheets this document shows.
    style_seen: u64,
    /// `fm`/`fu` of this frame, run once its commands are applied.
    pending_js: Vec<JsTask>,
    /// Events for the JavaScript DOM: target id, kind, record.
    pub(crate) js_fired: Vec<(u64, String, Json)>,
    /// The page's scripts, run when the engine starts (first `fm`).
    pub(crate) scripts: Vec<String>,
    /// The application's files, for a script the page loads.
    pub(crate) root: std::path::PathBuf,
    /// Commands applied so far, from any side: a frame compares it.
    pub(crate) applied: u64,
    #[cfg(feature = "js")]
    js: Option<crate::js::Js>,
    /// Whether the page (`index.html`) has scripts of its own: then the
    /// engine starts at once, not at the first React component.
    #[cfg_attr(not(feature = "js"), allow(dead_code))]
    pub(crate) page_has_scripts: bool,
    #[cfg(feature = "js")]
    js_failed: bool,
    /// Elements showing a published picture (`<img src="rustx-frame://…">`).
    pub(crate) pictures: HashMap<NodeId, crate::pictures::Shown>,
}

#[cfg_attr(not(feature = "js"), allow(dead_code))]
enum JsTask {
    Mount {
        id: u64,
        name: String,
        props: Json,
        children: Json,
    },
    Unmount(u64),
}

/// Ids of the page's own nodes JavaScript names (html, head, body): above
/// every id the runtime hands out, below those `js/dom.js` makes.
pub(crate) const ADOPTED_BASE: u64 = 1 << 39;
pub(crate) const JS_BASE: u64 = 1 << 40;

/// The error for a node of JavaScript's that is no longer in the document:
/// skipped, not a failure (see `apply`).
const GONE: &str = "a node the page made, freed with its container:";

const SVG_TAGS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "symbol",
    "use",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "textPath",
    "image",
    "linearGradient",
    "radialGradient",
    "stop",
    "pattern",
    "clipPath",
    "mask",
    "marker",
    "filter",
    "foreignObject",
    "feBlend",
    "feColorMatrix",
    "feComposite",
    "feFlood",
    "feGaussianBlur",
    "feMerge",
    "feMergeNode",
    "feOffset",
];

pub(crate) fn qual(name: &str, svg: bool) -> QualName {
    let ns: Namespace = if svg { ns!(svg) } else { ns!(html) };
    QualName::new(None, ns, LocalName::from(name))
}

pub(crate) fn attr_name(name: &str) -> QualName {
    QualName::new(None, ns!(), LocalName::from(name))
}

impl NativeDoc {
    /// `<div id="rustx-layer">` at the end of `<body>`: what floats over the
    /// page (`rustx::menu::show`) is drawn in it.
    fn make_layer(&mut self) -> Result<NodeId, String> {
        let mut inner = self.html.inner_mut();
        let body = inner
            .query_selector("body")
            .ok()
            .flatten()
            .or_else(|| inner.try_root_element().map(|e| e.id))
            .ok_or("no <body> for the layer")?;
        let mut m = inner.mutate();
        let id = m.create_element(
            qual("div", false),
            vec![blitz_dom::Attribute {
                name: attr_name("id"),
                value: rustx_runtime::dom::LAYER.into(),
            }],
        );
        m.append_children(body, &[id]);
        Ok(id)
    }

    /// The sheets the application set from Rust (`rustx::style`), when they
    /// changed: the text of `<style id="rustx-runtime-style">`, made on the
    /// first change. Returns whether the document changed.
    pub(crate) fn apply_runtime_style(&mut self) -> bool {
        let Some(css) = rustx_runtime::style::take_changed(&mut self.style_seen) else {
            return false;
        };
        let mut inner = self.html.inner_mut();
        let style = match inner.get_element_by_id("rustx-runtime-style") {
            Some(id) => id,
            None => {
                let Some(head) = inner
                    .query_selector("head")
                    .ok()
                    .flatten()
                    .or_else(|| inner.try_root_element().map(|e| e.id))
                else {
                    return false;
                };
                let mut m = inner.mutate();
                let id = m.create_element(
                    blitz_dom::QualName::new(
                        None,
                        blitz_dom::ns!(html),
                        blitz_dom::local_name!("style"),
                    ),
                    vec![blitz_dom::Attribute {
                        name: blitz_dom::QualName::new(
                            None,
                            blitz_dom::ns!(),
                            blitz_dom::local_name!("id"),
                        ),
                        value: "rustx-runtime-style".into(),
                    }],
                );
                m.append_children(head, &[id]);
                drop(m);
                id
            }
        };
        let text = inner
            .get_node(style)
            .and_then(|n| n.children.first().copied());
        let mut m = inner.mutate();
        match text {
            Some(text) => m.set_node_text(text, &css),
            None => {
                let text = m.create_text_node(&css);
                m.append_children(style, &[text]);
            }
        }
        drop(m);
        inner.process_style_element(style);
        true
    }
}

impl NativeDoc {
    /// A document to drive, from a parsed HTML document.
    pub fn new(html: HtmlDocument) -> Self {
        #[allow(unused_mut)]
        let mut doc = Self::bare(html);
        // `<rx-viewport3d>` written in the page's HTML, as the `.rsx` path's
        // (the `el` command below; a page script's elements come that way too).
        #[cfg(feature = "viewport3d")]
        doc.attach_viewports();
        doc
    }

    /// Each `<rx-viewport3d>` of the parsed document gets its widget; the
    /// attributes it already has (`id`) are replayed to it by Blitz.
    #[cfg(feature = "viewport3d")]
    fn attach_viewports(&mut self) {
        let mut inner = self.html.inner_mut();
        let found: Vec<NodeId> = inner
            .query_selector_all(crate::viewport3d::TAG)
            .map(|found| found.to_vec())
            .unwrap_or_default();
        for node in found {
            inner.set_custom_widget(node, Box::new(crate::viewport3d::Viewport3D::new()));
        }
    }

    fn bare(html: HtmlDocument) -> Self {
        Self {
            html,
            ids: HashMap::new(),
            rids: HashMap::new(),
            listening: HashSet::new(),
            fired: Vec::new(),
            bursts: Vec::new(),
            seqs: HashMap::new(),
            last_seq: 0,
            title: None,
            js_types: HashSet::new(),
            adopted: HashSet::new(),
            selects: HashSet::new(),
            open_list: None,
            gestures: Vec::new(),
            next_adopted: 0,
            style_seen: 0,
            pending_js: Vec::new(),
            js_fired: Vec::new(),
            scripts: Vec::new(),
            root: std::path::PathBuf::new(),
            applied: 0,
            #[cfg(feature = "js")]
            js: None,
            page_has_scripts: false,
            #[cfg(feature = "js")]
            js_failed: false,
            pictures: HashMap::new(),
        }
    }

    /// The ids of the document's elements, as the interpreter's `ready` sends them.
    pub fn element_ids(&self) -> Vec<String> {
        let doc = self.html.inner();
        doc.query_selector_all("[id]")
            .map(|found| {
                found
                    .iter()
                    .filter_map(|&n| {
                        doc.get_node(n)?
                            .attr(blitz_dom::local_name!("id"))
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The page's title when it changed since the last call: a `<title>`
    /// anywhere in the tree names the window, one per route.
    pub(crate) fn new_title(&mut self) -> Option<String> {
        let now = {
            let doc = self.html.inner();
            let found = doc.query_selector("title").ok().flatten()?;
            doc.get_node(found)?.text_content().trim().to_string()
        };
        (self.title.as_deref() != Some(now.as_str())).then(|| {
            self.title = Some(now.clone());
            now
        })
    }

    /// The page's own `<tag>` (html, head, body), named for JavaScript.
    #[cfg_attr(not(feature = "js"), allow(dead_code))]
    pub(crate) fn adopt_tag(&mut self, tag: &str) -> Option<u64> {
        let node = self.html.inner().query_selector(tag).ok().flatten()?;
        Some(self.adopt_node(node))
    }

    /// The number the page knows `node` by, given one if it has none: a
    /// node rustx made becomes one the page's JavaScript can hold.
    pub(crate) fn adopt_node(&mut self, node: NodeId) -> u64 {
        if let Some(id) = self.rids.get(&node) {
            return *id;
        }
        self.next_adopted += 1;
        let id = ADOPTED_BASE + self.next_adopted;
        self.bind(id, node);
        self.adopted.insert(id);
        id
    }

    /// Hands the handlers of the page's `.rsx` what a script dispatched:
    /// `kind` at `node`, and on its ancestors if it bubbles, wherever a
    /// handler listens. Delivered at the end of the JavaScript's turn.
    #[cfg_attr(not(feature = "js"), allow(dead_code))]
    pub(crate) fn fire_from_script(
        &mut self,
        node: NodeId,
        kind: &str,
        bubbles: bool,
        mut record: Json,
    ) {
        let seq = if kind == "input" {
            self.last_seq += 1;
            self.seqs.insert(node, self.last_seq);
            self.last_seq
        } else {
            0
        };
        let inner = self.html.inner();
        record["kind"] = Json::from(kind);
        record["value"] = Json::from(field_value(&inner, node).unwrap_or_default());
        record["checked"] = Json::from(field_checked(&inner, node));
        record["id"] = Json::from(
            inner
                .get_node(node)
                .and_then(|n| n.attr(blitz_dom::local_name!("id")))
                .unwrap_or(""),
        );
        let x = record["x"].as_f64().unwrap_or(0.0);
        let y = record["y"].as_f64().unwrap_or(0.0);
        let dispatch = next_dispatch();
        let mut at = Some(node);
        while let Some(n) = at {
            if let Some(rid) = self.rids.get(&n)
                && self.listening.contains(&(*rid, kind.to_string()))
            {
                let mut each = record.clone();
                // Where the pointer is on the element that listens, as
                // the window's own events say it.
                if let Some(r) = inner.get_client_bounding_rect(n) {
                    each["local_x"] = Json::from(x - r.x);
                    each["local_y"] = Json::from(y - r.y);
                    each["width"] = Json::from(r.width);
                    each["height"] = Json::from(r.height);
                }
                each["current_id"] = Json::from(
                    inner
                        .get_node(n)
                        .and_then(|n| n.attr(blitz_dom::local_name!("id")))
                        .unwrap_or(""),
                );
                self.fired.push(Fired {
                    node: *rid,
                    name: kind.to_string(),
                    record: each,
                    seq,
                    dispatch,
                });
            }
            if !bubbles {
                break;
            }
            at = inner.get_node(n).and_then(|n| n.parent);
        }
    }

    /// Run what this frame gave React, starting the engine if needed; then
    /// hand it the events the window had for it, and its due timers.
    #[cfg(feature = "js")]
    pub fn run_js(&mut self) {
        let tasks = std::mem::take(&mut self.pending_js);
        let events = std::mem::take(&mut self.js_fired);
        // The engine starts with the first React component, or at once
        // when the page has scripts of its own: a `<script>` in
        // `index.html` runs, as in a browser, components or not.
        if self.js.is_none() && (!tasks.is_empty() || self.page_has_scripts) && !self.js_failed {
            let scripts = std::mem::take(&mut self.scripts);
            self.js = crate::js::Js::start(self, &scripts);
            self.js_failed = self.js.is_none();
        }
        let Some(js) = self.js.take() else { return };
        for task in tasks {
            match task {
                JsTask::Mount {
                    id,
                    name,
                    props,
                    children,
                } => js.mount(self, id, &name, &props, &children),
                JsTask::Unmount(id) => js.unmount(self, id),
            }
        }
        for (target, kind, record) in events {
            js.event(self, target, &kind, &record);
        }
        js.tick(self);
        self.js = Some(js);
    }

    /// Frees now what the page's scripts no longer reach (done on its own
    /// when the window is idle, at most every two seconds), with the Blitz
    /// nodes behind it.
    #[cfg(feature = "js")]
    pub fn collect_garbage(&mut self) {
        let Some(js) = self.js.take() else { return };
        js.collect(self);
        self.js = Some(js);
    }

    /// Without the `js` feature there is no engine to run: a page that
    /// needs one is reported on stderr and its React nodes stay empty.
    #[cfg(not(feature = "js"))]
    pub fn run_js(&mut self) {
        if !self.pending_js.is_empty() {
            eprintln!(
                "rustx-native: this program was built without JavaScript (feature `js`): React nodes stay empty"
            );
        }
        self.pending_js.clear();
        self.js_fired.clear();
    }

    /// Bytes the JavaScript engine holds, once it runs.
    pub fn js_memory(&self) -> Option<i64> {
        #[cfg(feature = "js")]
        return self.js.as_ref().map(|j| j.memory());
        #[cfg(not(feature = "js"))]
        None
    }

    /// The scripts the engine runs when it starts (tests, embedders).
    pub fn set_scripts(&mut self, scripts: Vec<String>) {
        self.scripts = scripts;
    }

    /// The rustx id of the first element `selector` matches.
    pub fn id_of_selector(&self, selector: &str) -> Option<u64> {
        let node = self.html.inner().query_selector(selector).ok().flatten()?;
        self.rids.get(&node).copied()
    }

    /// The CSS animation and transition events of the last style pass, for the
    /// page's JavaScript (`animationend`, `transitionend`…): Radix's `Presence`
    /// unmounts a closing popover, dialog or menu only when its exit animation
    /// says it ended. Run at the next frame; the loop is woken for it.
    pub fn deliver_animation_events(&mut self) {
        let events = self.html.inner_mut().take_animation_events();
        if events.is_empty() {
            return;
        }
        for e in events {
            if self.html.inner().get_node(e.node).is_none() {
                continue;
            }
            let target = self.adopt_node(e.node);
            self.js_fired.push((
                target,
                e.kind.to_string(),
                serde_json::json!({ "name": e.name, "elapsed": e.elapsed }),
            ));
        }
        rustx_runtime::host::wake();
    }

    /// An event for the page's JavaScript, as the window would give it.
    pub fn push_js_event(&mut self, target: u64, kind: &str, record: Json) {
        self.js_fired.push((target, kind.to_string(), record));
    }

    fn bind(&mut self, id: u64, node: NodeId) {
        self.ids.insert(id, node);
        self.rids.insert(node, id);
    }

    /// Apply commands written as JSON (the page's script, a test).
    /// Returns how many were applied.
    pub fn apply(&mut self, ops: &[Json]) -> usize {
        let mut applied = 0;
        for json in ops {
            let done = Op::from_json(json).and_then(|op| self.apply_one(&op));
            applied += self.count(done, json);
        }
        applied
    }

    /// Apply one frame's commands, as the runtime wrote them. Returns how
    /// many were applied.
    pub fn apply_ops(&mut self, ops: &[Op]) -> usize {
        let mut applied = 0;
        for op in ops {
            self.note_select(op);
            let done = self.apply_one(op);
            applied += self.count(done, op);
        }
        self.mark_selects();
        applied
    }

    /// The `<select>` this command of the runtime may change the option on
    /// show of: its own value, an option's, an option added or taken away.
    /// Before the command, while a removed option still has its parent.
    fn note_select(&mut self, op: &Op) {
        let node = match op {
            Op::SetAttribute { node, .. }
            | Op::SetProperty { node, .. }
            | Op::RemoveAttribute { node, .. }
            | Op::Remove { node } => *node,
            Op::Append { parent, .. } | Op::InsertBefore { parent, .. } => *parent,
            _ => return,
        };
        let Some(&at) = self.ids.get(&node) else {
            return;
        };
        let doc = self.html.inner();
        let mut walk = Some(at);
        for _ in 0..3 {
            let Some(n) = walk.and_then(|n| doc.get_node(n)) else {
                return;
            };
            if n.data
                .is_element_with_tag_name(&blitz_dom::local_name!("select"))
            {
                self.selects.insert(n.id);
                return;
            }
            walk = n.parent;
        }
    }

    /// Blitz draws no `<select>`: the user-agent sheet shows the option
    /// marked `data-rustx-shown` and hides the others. `js/dom.js` marks
    /// those of the page's script; this marks the runtime's, which the
    /// script never sees. The chosen option: the last marked `selected`,
    /// else the one whose value is the select's `value`, else the first
    /// that is not disabled.
    fn mark_selects(&mut self) {
        for select in std::mem::take(&mut self.selects) {
            self.mark_select(select);
        }
    }

    pub(crate) fn mark_select(&mut self, select: NodeId) {
        {
            let (options, chosen) = {
                let doc = self.html.inner();
                let Some(node) = doc.get_node(select) else {
                    return;
                };
                if node.attr(blitz_dom::local_name!("multiple")).is_some() {
                    return;
                }
                let mut options = Vec::new();
                for child in &node.children {
                    let Some(c) = doc.get_node(*child) else {
                        continue;
                    };
                    if c.data
                        .is_element_with_tag_name(&blitz_dom::local_name!("option"))
                    {
                        options.push(*child);
                    } else if c
                        .data
                        .is_element_with_tag_name(&blitz_dom::local_name!("optgroup"))
                    {
                        options.extend(c.children.iter().copied().filter(|g| {
                            doc.get_node(*g).is_some_and(|g| {
                                g.data
                                    .is_element_with_tag_name(&blitz_dom::local_name!("option"))
                            })
                        }));
                    }
                }
                let attr = |n: NodeId, name: blitz_dom::LocalName| {
                    doc.get_node(n)
                        .and_then(|n| n.attr(name))
                        .map(str::to_string)
                };
                let value_of = |n: NodeId| {
                    attr(n, blitz_dom::local_name!("value")).unwrap_or_else(|| {
                        doc.get_node(n)
                            .map(|n| n.text_content())
                            .unwrap_or_default()
                    })
                };
                let wanted = attr(select, blitz_dom::local_name!("value"));
                let chosen = options
                    .iter()
                    .rev()
                    .find(|o| attr(**o, blitz_dom::local_name!("selected")).is_some())
                    .or_else(|| {
                        wanted
                            .as_ref()
                            .and_then(|v| options.iter().find(|o| value_of(**o) == *v))
                    })
                    .or_else(|| {
                        options
                            .iter()
                            .find(|o| attr(**o, blitz_dom::local_name!("disabled")).is_none())
                    })
                    .copied();
                (options, chosen)
            };
            let mut doc = self.html.inner_mut();
            let mut m = DocumentMutator::new(&mut doc);
            for option in options {
                if Some(option) == chosen {
                    m.set_attribute(option, attr_name("data-rustx-shown"), "");
                } else {
                    m.clear_attribute(option, attr_name("data-rustx-shown"));
                }
            }
        }
    }

    fn count(&mut self, done: Result<(), String>, op: &dyn std::fmt::Display) -> usize {
        match done {
            Ok(()) => {
                self.applied += 1;
                1
            }
            // A node JavaScript made that went with a container rustx
            // removed (a route left, a React island unmounted): Blitz
            // freed it, the page may still hold it and change it, as a
            // browser lets it change a detached node. Nothing to show.
            Err(why) if why.starts_with(GONE) => 0,
            Err(why) => {
                crate::headless::failed(format_args!("{why}: {op}"));
                0
            }
        }
    }

    fn node(&self, id: u64) -> Result<NodeId, String> {
        self.ids.get(&id).copied().ok_or_else(|| {
            if id >= JS_BASE {
                format!("{GONE} {id}")
            } else {
                format!("unknown node {id}")
            }
        })
    }

    /// A text node or a comment has no children: Blitz panics on one, a
    /// browser throws. Refused here, as a command the page got wrong.
    /// What `appendChild` and `insertBefore` check before they move a node
    /// (HierarchyRequestError, NotFoundError): Blitz assumes it, and panics
    /// or makes a cycle when it is not so.
    fn check_insert(
        &self,
        parent: NodeId,
        child: NodeId,
        anchor: Option<NodeId>,
    ) -> Result<(), String> {
        let doc = self.html.inner();
        let node = doc.get_node(parent).ok_or("no parent")?;
        if node.is_text_node() || matches!(node.data, blitz_dom::node::NodeData::Comment { .. }) {
            return Err("a text node or comment cannot have children".into());
        }
        let moved = doc.get_node(child).ok_or("no child")?;
        if matches!(moved.data, blitz_dom::node::NodeData::Document(_)) {
            return Err("the document cannot be moved".into());
        }
        // The child may not be the parent or one of its ancestors.
        let mut at = Some(parent);
        while let Some(id) = at {
            if id == child {
                return Err("a node cannot be put inside itself".into());
            }
            at = doc.get_node(id).and_then(|n| n.parent);
        }
        if let Some(anchor) = anchor {
            if anchor == child {
                return Err("a node cannot be inserted before itself".into());
            }
            if doc.get_node(anchor).and_then(|n| n.parent) != Some(parent) {
                return Err("the anchor is not a child of the parent".into());
            }
        }
        Ok(())
    }

    fn apply_one(&mut self, op: &Op) -> Result<(), String> {
        match op {
            Op::Element { node: id, tag } => {
                let (id, tag) = (*id, tag.clone());
                let svg = SVG_TAGS.contains(&tag.as_str());
                let node = DocumentMutator::new(&mut self.html.inner_mut())
                    .create_element(qual(&tag, svg), Vec::new());
                #[cfg(feature = "viewport3d")]
                if tag == crate::viewport3d::TAG {
                    self.html
                        .inner_mut()
                        .set_custom_widget(node, Box::new(crate::viewport3d::Viewport3D::new()));
                }
                self.bind(id, node);
            }
            Op::Text { node: id, text } => {
                let node = DocumentMutator::new(&mut self.html.inner_mut()).create_text_node(text);
                self.bind(*id, node);
            }
            Op::By {
                node: id,
                id: element,
            } => {
                let existing = self.html.inner().get_element_by_id(element);
                let found = match existing {
                    Some(found) => found,
                    None if element == rustx_runtime::dom::LAYER => self.make_layer()?,
                    None => return Err(format!("no element #{element}")),
                };
                self.bind(*id, found);
            }
            Op::SetText { node, text } => {
                let node = self.node(*node)?;
                // `textContent` of a text node is its data: no child to add
                // (Blitz panics on children under a text node).
                if self
                    .html
                    .inner()
                    .get_node(node)
                    .is_some_and(|n| n.is_text_node())
                {
                    DocumentMutator::new(&mut self.html.inner_mut()).set_node_text(node, text);
                    return Ok(());
                }
                let children: Vec<NodeId> = self
                    .html
                    .inner()
                    .get_node(node)
                    .map(|n| n.children.to_vec())
                    .unwrap_or_default();
                let mut dropped = Vec::new();
                {
                    let mut doc = self.html.inner_mut();
                    let mut m = DocumentMutator::new(&mut doc);
                    for c in children {
                        m.remove_and_drop_node_with(c, &mut |n| dropped.push(n));
                    }
                    let t = m.create_text_node(text);
                    m.append_children(node, &[t]);
                }
                for n in dropped {
                    self.forget_one(n);
                }
            }
            Op::SetAttribute {
                node,
                name: written,
                value,
            } => {
                let node = self.node(*node)?;
                // A `contenteditable` is edited by js/dom.js (selection,
                // caret, typing): a page written only in `.rsx` starts the
                // engine for it, as a page with scripts does.
                if written.eq_ignore_ascii_case("contenteditable") && value != "false" {
                    self.page_has_scripts = true;
                    // Its pointer and keys go to the engine, which places
                    // the caret and types (the default actions of dom.js).
                    let id = self.adopt_node(node);
                    self.adopted.insert(id);
                    for kind in ["mousedown", "mouseup", "click", "keydown", "focus"] {
                        self.js_types.insert(kind.to_string());
                    }
                }
                let mut name = attr_name(written);
                if written == "src"
                    && let Some(instead) = crate::pictures::src_set(self, node, value)
                {
                    DocumentMutator::new(&mut self.html.inner_mut()).clear_attribute(node, name);
                    name = instead;
                }
                DocumentMutator::new(&mut self.html.inner_mut()).set_attribute(node, name, value);
            }
            Op::RemoveAttribute { node, name } => {
                let node = self.node(*node)?;
                if name == "src" {
                    self.pictures.remove(&node);
                }
                DocumentMutator::new(&mut self.html.inner_mut())
                    .clear_attribute(node, attr_name(name));
            }
            Op::SetProperty {
                node,
                name,
                value,
                ack,
            } => {
                // A live property: value and checked are the ones a page writes.
                let node = self.node(*node)?;
                if name == "value"
                    && let Property::Text(v) = value
                {
                    // As the interpreter: an answer to an older keystroke, or the
                    // value already there, would only move the caret.
                    if *ack < self.seqs.get(&node).copied().unwrap_or(0)
                        || field_value(&self.html.inner(), node).as_deref() == Some(v.as_str())
                    {
                        return Ok(());
                    }
                }
                let mut doc = self.html.inner_mut();
                let mut m = DocumentMutator::new(&mut doc);
                match value {
                    Property::Flag(true) => m.set_attribute(node, attr_name(name), ""),
                    Property::Flag(false) => m.clear_attribute(node, attr_name(name)),
                    Property::Text(s) => m.set_attribute(node, attr_name(name), s),
                }
            }
            Op::Append { parent, child } => {
                let (parent, child) = (self.node(*parent)?, self.node(*child)?);
                self.check_insert(parent, child, None)?;
                DocumentMutator::new(&mut self.html.inner_mut()).append_children(parent, &[child]);
            }
            Op::InsertBefore {
                parent,
                child,
                before,
            } => {
                let (parent, child) = (self.node(*parent)?, self.node(*child)?);
                let before = match before {
                    None => None,
                    Some(anchor) => Some(self.node(*anchor)?),
                };
                self.check_insert(parent, child, before)?;
                let mut doc = self.html.inner_mut();
                let mut m = DocumentMutator::new(&mut doc);
                match before {
                    Some(anchor) => m.insert_nodes_before(anchor, &[child]),
                    None => m.append_children(parent, &[child]),
                }
            }
            Op::Remove { node } => {
                // Gone for good: the Blitz nodes are freed with their ids.
                let Ok(node) = self.node(*node) else {
                    return Ok(());
                };
                let mut dropped = Vec::new();
                DocumentMutator::new(&mut self.html.inner_mut())
                    .remove_and_drop_node_with(node, &mut |n| dropped.push(n));
                for n in dropped {
                    self.forget_one(n);
                }
            }
            Op::Detach { node } => {
                // Out of the tree, kept: the page's DOM may put it back.
                // Unknown: an ancestor was removed for good first (the
                // runtime's `rm` runs before React's unmount), so it is out
                // of the tree already, which is all a detach asks.
                let Ok(node) = self.node(*node) else {
                    return Ok(());
                };
                DocumentMutator::new(&mut self.html.inner_mut()).remove_node(node);
            }
            Op::SetData { node, text } => {
                let node = self.node(*node)?;
                DocumentMutator::new(&mut self.html.inner_mut()).set_node_text(node, text);
            }
            Op::Listen { node, kind } => {
                self.listening.insert((*node, kind.clone()));
            }
            Op::Mount {
                node,
                component,
                props,
                children,
            } => {
                self.adopted.insert(*node);
                self.pending_js.push(JsTask::Mount {
                    id: *node,
                    name: component.clone(),
                    props: props.clone(),
                    children: children.clone(),
                });
            }
            Op::Unmount { node } => self.pending_js.push(JsTask::Unmount(*node)),
        }
        Ok(())
    }

    fn forget_one(&mut self, n: NodeId) {
        if let Some(id) = self.rids.remove(&n) {
            self.ids.remove(&id);
            self.listening.retain(|(i, _)| *i != id);
        }
        self.seqs.remove(&n);
        self.pictures.remove(&n);
    }
}

impl Document for NativeDoc {
    fn inner(&self) -> DocGuard<'_> {
        self.html.inner()
    }

    fn inner_mut(&mut self) -> DocGuardMut<'_> {
        self.html.inner_mut()
    }

    fn handle_ui_event(&mut self, event: blitz_traits::events::UiEvent) {
        crate::events::handle(self, event);
    }

    fn poll(&mut self, _task_context: Option<std::task::Context<'_>>) -> bool {
        crate::host::frame(self)
    }

    // Blitz's own, timed for `RUSTX_FRAME_LOG`.
    fn resolve_and_settle(
        &mut self,
        now: blitz_traits::time::Timestamp,
        waker: Option<&std::task::Waker>,
    ) {
        let started = std::time::Instant::now();
        let mut pending = {
            let mut inner = self.inner_mut();
            inner.resolve_frame(now);
            inner.has_pending_events()
        };
        self.deliver_animation_events();
        let first = started.elapsed();
        let mut passes = 0;
        while pending {
            if passes == 3 {
                if let Some(waker) = waker {
                    waker.wake_by_ref();
                }
                break;
            }
            let changed = self.poll(waker.map(std::task::Context::from_waker));
            if !changed && self.inner().has_pending_events() {
                break;
            }
            pending = {
                let mut inner = self.inner_mut();
                inner.resolve_at_frame_time();
                inner.has_pending_events()
            };
            passes += 1;
        }
        if crate::render::frame_log() && self.inner().is_animating() {
            animating_now(&self.inner());
        }
        if crate::render::frame_log() {
            eprintln!(
                "rustx-native resolve: style and layout {:.2} ms, {passes} settle passes, {:.2} ms in all",
                first.as_secs_f64() * 1000.0,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}

/// The frame log: once a second while the window animates, the elements
/// whose style names a CSS animation (an animation nobody sees still costs a
/// frame each 16 ms: this is how to find it).
fn animating_now(doc: &blitz_dom::BaseDocument) {
    thread_local! {
        static LAST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    }
    let due = LAST.with(|l| {
        let due = l.get().is_none_or(|t| t.elapsed().as_secs() >= 1);
        if due {
            l.set(Some(std::time::Instant::now()));
        }
        due
    });
    if !due {
        return;
    }
    let mut found = Vec::new();
    for (_, node) in doc.tree().iter() {
        let Some(el) = node.element_data() else {
            continue;
        };
        let Some(style) = node.primary_styles() else {
            continue;
        };
        let names: Vec<String> = style
            .get_ui()
            .animation_name_iter()
            .filter_map(|n| n.as_atom().map(|a| a.to_string()))
            .collect();
        if names.is_empty() {
            continue;
        }
        let class = el.attr(blitz_dom::local_name!("class")).unwrap_or("");
        found.push(format!(
            "<{} class=\"{:.80}\"> {}",
            el.name.local,
            class,
            names.join(",")
        ));
    }
    eprintln!(
        "rustx-native animating: {} element(s) with a CSS animation: {}",
        found.len(),
        found.join(" | ")
    );
}

/// What a field holds now: the text being edited, else its `value` attribute.
pub(crate) fn field_value(doc: &blitz_dom::BaseDocument, node: NodeId) -> Option<String> {
    let el = doc.get_node(node)?.element_data()?;
    match el.text_input_data() {
        Some(t) => Some(t.editor.raw_text().to_string()),
        None => el.attr(blitz_dom::local_name!("value")).map(str::to_string),
    }
}

/// Whether a checkbox or radio is checked now.
pub(crate) fn field_checked(doc: &blitz_dom::BaseDocument, node: NodeId) -> bool {
    doc.get_node(node)
        .and_then(|n| n.element_data())
        .is_some_and(|el| {
            el.checkbox_input_checked()
                .unwrap_or_else(|| el.attr(blitz_dom::local_name!("checked")).is_some())
        })
}

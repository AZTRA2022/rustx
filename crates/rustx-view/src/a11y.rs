//! What a screen reader reads (feature `a11y`): an AccessKit tree of the
//! elements on screen, with their roles, names, values and places, and the
//! two actions a reader asks for, a click and the focus.

use std::collections::HashMap;
use std::sync::mpsc;

use accesskit::{Action, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use accesskit_xplat::{Adapter, EventHandler, WindowEvent as Asked};
use winit::event::WindowEvent;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::Window;

use crate::tree::{Id, Tree};
use crate::view::{self, View};

/// The window's own node; an element `id` is `id + 1`.
const WINDOW: NodeId = NodeId(0);

pub(crate) fn node_of(id: Id) -> NodeId {
    NodeId(id as u64 + 1)
}

pub(crate) fn id_of(node: NodeId) -> Option<Id> {
    node.0.checked_sub(1).map(|n| n as Id)
}

/// What a reader asked, for the engine to do on its own thread.
pub(crate) enum Request {
    /// A reader started: it needs the whole tree.
    Tree,
    Click(Id),
    Focus(Id),
}

pub(crate) struct Access {
    adapter: Adapter,
    asked: mpsc::Receiver<Request>,
}

struct Handler(mpsc::Sender<Request>);

impl EventHandler for Handler {
    fn handle_accesskit_event(&self, event: Asked) {
        let request = match event {
            Asked::InitialTreeRequested => Request::Tree,
            Asked::ActionRequested(r) => match (r.action, id_of(r.target_node)) {
                (Action::Click, Some(id)) => Request::Click(id),
                (Action::Focus, Some(id)) => Request::Focus(id),
                _ => return,
            },
            Asked::AccessibilityDeactivated => return,
        };
        let _ = self.0.send(request);
        // The engine reads it on its next wake.
        rustx_runtime::host::wake();
    }
}

impl Access {
    /// Before the window is shown: AccessKit must know it first.
    pub(crate) fn new(window: &dyn Window) -> Option<Access> {
        let handle = window.window_handle().ok()?.as_raw();
        let (send, asked) = mpsc::channel();
        Some(Access {
            adapter: Adapter::with_combined_handler(handle, std::sync::Arc::new(Handler(send))),
            asked,
        })
    }

    pub(crate) fn asked(&self) -> Vec<Request> {
        self.asked.try_iter().collect()
    }

    /// Sent only while a reader listens; built only then.
    pub(crate) fn update(&mut self, tree: &Tree, view: &View, scale: f64) {
        self.adapter
            .update_if_active(|| build(tree, view, view.state.focus, scale));
    }

    pub(crate) fn window_event(&mut self, window: &dyn Window, event: &WindowEvent) {
        match event {
            WindowEvent::Focused(focused) => self.adapter.set_focus(*focused),
            WindowEvent::Moved(_) | WindowEvent::SurfaceResized(_) => {
                let at = |p: winit::dpi::PhysicalPosition<i32>| (p.x as f64, p.y as f64);
                let outer = at(window.outer_position().unwrap_or_default());
                let outer_size = window.outer_size();
                let inner = window.surface_position();
                let inner_size = window.surface_size();
                self.adapter.set_window_bounds(
                    Rect::from_origin_size(
                        outer,
                        (outer_size.width as f64, outer_size.height as f64),
                    ),
                    Rect::from_origin_size(
                        (inner.x as f64, inner.y as f64),
                        (inner_size.width as f64, inner_size.height as f64),
                    ),
                );
            }
            _ => {}
        }
    }
}

/// Whether a reader's click on `id` is the element's own action.
pub(crate) fn clickable(tree: &Tree, id: Id) -> bool {
    let n = tree.get(id);
    matches!(n.tag.as_str(), "button" | "a" | "summary")
        || view::is_check(tree, id)
        || matches!(
            n.attr("role"),
            Some("button" | "link" | "tab" | "menuitem" | "switch")
        )
}

fn role_of(tree: &Tree, id: Id) -> Role {
    let n = tree.get(id);
    let named = n.attr("role").and_then(|r| {
        Some(match r {
            "button" => Role::Button,
            "link" => Role::Link,
            "checkbox" => Role::CheckBox,
            "switch" => Role::Switch,
            "dialog" | "alertdialog" => Role::Dialog,
            "tab" => Role::Tab,
            "tablist" => Role::TabList,
            "menu" => Role::Menu,
            "menuitem" => Role::MenuItem,
            "heading" => Role::Heading,
            "list" => Role::List,
            "listitem" => Role::ListItem,
            "img" => Role::Image,
            "navigation" => Role::Navigation,
            "main" => Role::Main,
            "progressbar" => Role::ProgressIndicator,
            _ => return None,
        })
    });
    if let Some(role) = named {
        return role;
    }
    match n.tag.as_str() {
        "button" => Role::Button,
        "a" if n.attr("href").is_some() => Role::Link,
        "input" => match n.attr("type").unwrap_or("text") {
            "checkbox" => Role::CheckBox,
            "radio" => Role::RadioButton,
            "range" => Role::Slider,
            "password" => Role::PasswordInput,
            "button" | "submit" | "reset" => Role::Button,
            _ => Role::TextInput,
        },
        "textarea" | "rx-editor" => Role::MultilineTextInput,
        "select" => Role::ComboBox,
        "img" | "svg" => Role::Image,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Role::Heading,
        "p" => Role::Paragraph,
        "ul" | "ol" => Role::List,
        "li" => Role::ListItem,
        "label" => Role::Label,
        "nav" => Role::Navigation,
        "main" => Role::Main,
        "header" => Role::Header,
        "footer" => Role::Footer,
        "dialog" => Role::Dialog,
        "progress" => Role::ProgressIndicator,
        "table" => Role::Table,
        "tr" => Role::Row,
        "td" | "th" => Role::Cell,
        _ => Role::GenericContainer,
    }
}

/// The whole tree: the window, then each element laid out on screen. An
/// element with no box (`display: none`) is left out with what it holds.
pub(crate) fn build(tree: &Tree, view: &View, focus: Option<Id>, scale: f64) -> TreeUpdate {
    let mut boxes: HashMap<Id, kurbo::Rect> = HashMap::new();
    for p in view.placed.iter().filter(|p| !p.anonymous) {
        boxes
            .entry(p.node)
            .or_insert_with(|| p.xf.transform_rect_bbox(p.rect));
    }
    let mut nodes = Vec::new();
    let body = tree.body();
    let children = element(tree, view, &boxes, body, scale, &mut nodes);
    let mut window = Node::new(Role::Window);
    if let Some(title) = &tree.title {
        window.set_label(title.as_str());
    }
    window.set_children(children);
    nodes.push((WINDOW, window));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(WINDOW)),
        tree_id: TreeId::ROOT,
        focus: focus.map_or(WINDOW, node_of),
    }
}

/// `id`'s node and its children's, pushed to `out`; what goes under its
/// parent: itself, or its children when it has no box of its own.
fn element(
    tree: &Tree,
    view: &View,
    boxes: &HashMap<Id, kurbo::Rect>,
    id: Id,
    scale: f64,
    out: &mut Vec<(NodeId, Node)>,
) -> Vec<NodeId> {
    let n = tree.get(id);
    if n.is_text() {
        let text = n.text.trim();
        if text.is_empty() {
            return Vec::new();
        }
        let mut node = Node::new(Role::TextRun);
        node.set_value(text);
        out.push((node_of(id), node));
        return vec![node_of(id)];
    }
    if matches!(n.tag.as_str(), "script" | "style" | "head" | "template")
        || n.attr("aria-hidden") == Some("true")
    {
        return Vec::new();
    }
    let Some(rect) = boxes.get(&id) else {
        return Vec::new();
    };
    let mut children = Vec::new();
    for &c in &n.children {
        children.extend(element(tree, view, boxes, c, scale, out));
    }
    let role = role_of(tree, id);
    let mut node = Node::new(role);
    node.set_bounds(Rect::new(
        rect.x0 * scale,
        rect.y0 * scale,
        rect.x1 * scale,
        rect.y1 * scale,
    ));
    let label = n
        .attr("aria-label")
        .or(n.attr("alt"))
        .or(n.attr("title"))
        .map(str::to_string)
        .or_else(|| {
            matches!(
                role,
                Role::Button | Role::Link | Role::Heading | Role::Tab | Role::MenuItem
            )
            .then(|| tree.text_of(id).trim().to_string())
        })
        .or_else(|| n.attr("placeholder").map(str::to_string));
    if let Some(label) = label.filter(|l| !l.is_empty()) {
        node.set_label(label);
    }
    match role {
        Role::TextInput | Role::PasswordInput | Role::MultilineTextInput | Role::ComboBox => {
            let value = match view.rich.get(&id) {
                Some(r) => r.editor.text(),
                None if role == Role::PasswordInput => String::new(),
                None if n.tag == "textarea" => tree.text_of(id),
                None => n.attr("value").unwrap_or("").to_string(),
            };
            node.set_value(value);
        }
        Role::CheckBox | Role::RadioButton | Role::Switch => {
            let on = n.attr("checked").is_some() || n.attr("aria-checked") == Some("true");
            node.set_toggled(if on { Toggled::True } else { Toggled::False });
        }
        Role::Heading => {
            let level = n.tag.strip_prefix('h').and_then(|l| l.parse().ok());
            if let Some(level) = level.or(n.attr("aria-level").and_then(|l| l.parse().ok())) {
                node.set_level(level);
            }
        }
        _ => {}
    }
    if n.attr("disabled").is_some() || n.attr("aria-disabled") == Some("true") {
        node.set_disabled();
    }
    if view::focusable(tree, id) {
        node.add_action(Action::Focus);
    }
    if clickable(tree, id) {
        node.add_action(Action::Click);
    }
    node.set_children(children);
    out.push((node_of(id), node));
    vec![node_of(id)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A page read as a reader reads it: roles, names, values, what is
    /// hidden left out, and where the focus is.
    #[test]
    fn a_page_is_read_with_its_roles_names_and_values() {
        let mut tree = Tree::new(&["app".into()]);
        tree.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "h1"]),
            json!(["tx", 3, "Settings"]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
            json!(["el", 4, "button"]),
            json!(["tx", 5, "Save"]),
            json!(["ap", 4, 5]),
            json!(["ap", 1, 4]),
            json!(["el", 6, "input"]),
            json!(["sa", 6, "type", "checkbox"]),
            json!(["sa", 6, "checked", ""]),
            json!(["sa", 6, "aria-label", "On login"]),
            json!(["ap", 1, 6]),
            json!(["el", 7, "input"]),
            json!(["sa", 7, "value", "Ada"]),
            json!(["ap", 1, 7]),
            json!(["el", 8, "div"]),
            json!(["sa", 8, "style", "display:none"]),
            json!(["el", 9, "button"]),
            json!(["ap", 8, 9]),
            json!(["ap", 1, 8]),
        ]);
        let mut view = View::new();
        view.layout(&tree, (400.0, 300.0));
        let button = tree.of_runtime(4).unwrap();
        let update = build(&tree, &view, Some(button), 2.0);
        let get = |runtime: u64| {
            let id = node_of(tree.of_runtime(runtime).unwrap());
            update.nodes.iter().find(|(n, _)| *n == id).map(|(_, n)| n)
        };
        let h1 = get(2).unwrap();
        assert_eq!(h1.role(), Role::Heading);
        assert_eq!(h1.label(), Some("Settings"));
        assert_eq!(h1.level(), Some(1));
        let save = get(4).unwrap();
        assert_eq!(save.role(), Role::Button);
        assert_eq!(save.label(), Some("Save"));
        assert!(save.supports_action(Action::Click));
        assert!(save.supports_action(Action::Focus));
        // Bounds in the window's pixels: twice the CSS size at scale 2.
        let b = save.bounds().unwrap();
        let css = view.window_rect_of(button).unwrap();
        assert!((b.width() - css.width() * 2.0).abs() < 0.5, "{b:?} {css:?}");
        let check = get(6).unwrap();
        assert_eq!(check.role(), Role::CheckBox);
        assert_eq!(check.toggled(), Some(Toggled::True));
        assert_eq!(check.label(), Some("On login"));
        let field = get(7).unwrap();
        assert_eq!(field.role(), Role::TextInput);
        assert_eq!(field.value(), Some("Ada"));
        // Hidden: neither the box nor what it holds.
        assert!(get(8).is_none() && get(9).is_none());
        assert_eq!(update.focus, node_of(button));
        // Every child named is in the update.
        for (_, n) in &update.nodes {
            for c in n.children() {
                assert!(update.nodes.iter().any(|(id, _)| id == c), "{c:?}");
            }
        }
    }
}

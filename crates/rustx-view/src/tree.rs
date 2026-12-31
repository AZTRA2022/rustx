//! The page as rustx's runtime writes it: the commands of
//! `rustx_runtime::dom` (`["el", id, tag]`, `["ap", parent, child]`…)
//! applied to an arena of nodes. No HTML parser, no DOM: elements, text,
//! attributes and the events someone listens to.

use std::collections::{HashMap, HashSet};

use rustx_runtime::{Op, Property};
use serde_json::Value as Json;

pub type Id = usize;

#[derive(Debug, Default)]
pub struct Node {
    /// Empty for a text node.
    pub tag: String,
    pub text: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Id>,
    pub parent: Option<Id>,
    /// The runtime's id for this node, which events are sent with.
    pub runtime: u64,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn is_text(&self) -> bool {
        self.tag.is_empty()
    }
}

pub struct Tree {
    nodes: Vec<Option<Node>>,
    free: Vec<Id>,
    /// Slots freed since the engine last looked: what it keeps by id must go.
    pub freed: Vec<Id>,
    by_runtime: HashMap<u64, Id>,
    pub listening: HashSet<(u64, String)>,
    pub root: Id,
    pub title: Option<String>,
    /// Bumped by every change, so a frame knows whether to lay out again.
    pub version: u64,
    /// The text of `<style>` elements the runtime wrote, when it changed.
    pub styles_changed: bool,
    /// When each slot last changed itself (its attributes, its children, the
    /// text right in it), and when anything under it did: stamps of `clock`,
    /// so a restyle and a layout redo only what changed since their own stamp.
    own: Vec<u64>,
    under: Vec<u64>,
    clock: u64,
}

impl Tree {
    /// `<html><body>` with an empty `<div id>` for each id the page's
    /// `index.html` names: where the runtime mounts its pages.
    pub fn new(ids: &[String]) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            free: Vec::new(),
            freed: Vec::new(),
            by_runtime: HashMap::new(),
            listening: HashSet::new(),
            root: 0,
            title: None,
            version: 0,
            styles_changed: false,
            own: Vec::new(),
            under: Vec::new(),
            clock: 0,
        };
        tree.root = tree.make("html", "");
        let body = tree.make("body", "");
        tree.append(tree.root, body);
        for id in ids {
            let div = tree.make("div", "");
            tree.get_mut(div).attrs.push(("id".into(), id.clone()));
            tree.append(body, div);
        }
        tree
    }

    fn make(&mut self, tag: &str, text: &str) -> Id {
        let node = Node {
            tag: tag.into(),
            text: text.into(),
            ..Default::default()
        };
        let id = match self.free.pop() {
            Some(id) => {
                self.nodes[id] = Some(node);
                id
            }
            None => {
                self.nodes.push(Some(node));
                self.own.push(0);
                self.under.push(0);
                self.nodes.len() - 1
            }
        };
        self.touch(id);
        id
    }

    /// `id` changed: stamped, and every node above it has a change under it.
    /// A text node's change is its parent's (`:empty`, the parent's runs).
    fn touch(&mut self, id: Id) {
        self.clock += 1;
        let id = match self.nodes[id].as_ref() {
            Some(n) if n.is_text() => n.parent.unwrap_or(id),
            _ => id,
        };
        self.own[id] = self.clock;
        let mut at = Some(id);
        while let Some(n) = at {
            self.under[n] = self.clock;
            at = self.parent_of(n);
        }
    }

    /// The stamp of the last change to the tree.
    pub fn stamp(&self) -> u64 {
        self.clock
    }

    /// The stamp of `id`'s last change of its own: its attributes, its
    /// children, the text right in it.
    pub fn changed_at(&self, id: Id) -> u64 {
        self.own.get(id).copied().unwrap_or(u64::MAX)
    }

    /// The stamp of the last change at or under `id`.
    pub fn changed_under(&self, id: Id) -> u64 {
        self.under.get(id).copied().unwrap_or(u64::MAX)
    }

    pub fn get(&self, id: Id) -> &Node {
        self.nodes[id].as_ref().expect("a live node")
    }

    /// The parent of a live node; `None` for the root or a freed slot.
    pub fn parent_of(&self, id: Id) -> Option<Id> {
        self.nodes
            .get(id)
            .and_then(Option::as_ref)
            .and_then(|n| n.parent)
    }

    /// How many slots the arena has: every id is below it.
    pub fn capacity(&self) -> usize {
        self.nodes.len()
    }

    /// The text under a node, in order.
    pub fn text_of(&self, id: Id) -> String {
        let mut out = String::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = self.get(n);
            out.push_str(&node.text);
            stack.extend(node.children.iter().rev());
        }
        out
    }

    /// Every node under `id`, in document order.
    pub fn descendants(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut stack: Vec<Id> = self.get(id).children.iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            out.push(n);
            stack.extend(self.get(n).children.iter().rev());
        }
        out
    }

    /// Change an attribute from the engine's side (a field typed in, a box ticked).
    pub fn set_attr(&mut self, id: Id, name: &str, value: Option<&str>) {
        let attrs = &mut self.get_mut(id).attrs;
        attrs.retain(|(n, _)| n != name);
        if let Some(v) = value {
            attrs.push((name.to_string(), v.to_string()));
        }
        self.touch(id);
        self.version += 1;
    }

    /// The text of every `<style>` element, in document order.
    pub fn style_text(&self) -> String {
        self.descendants(self.root)
            .into_iter()
            .filter(|&n| self.get(n).tag == "style")
            .map(|n| self.text_of(n))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn get_mut(&mut self, id: Id) -> &mut Node {
        self.nodes[id].as_mut().expect("a live node")
    }

    pub fn body(&self) -> Id {
        self.get(self.root).children[0]
    }

    fn by_id(&self, wanted: &str) -> Option<Id> {
        let mut stack = vec![self.root];
        while let Some(n) = stack.pop() {
            if self.get(n).attr("id") == Some(wanted) {
                return Some(n);
            }
            stack.extend(self.get(n).children.iter().copied());
        }
        None
    }

    fn detach(&mut self, child: Id) {
        if let Some(parent) = self.get_mut(child).parent.take() {
            self.get_mut(parent).children.retain(|&c| c != child);
            self.touch(parent);
        }
    }

    fn append(&mut self, parent: Id, child: Id) {
        self.detach(child);
        self.get_mut(child).parent = Some(parent);
        self.get_mut(parent).children.push(child);
        // Moved: other ancestors, other siblings, for its whole subtree.
        self.touch(parent);
        self.touch(child);
    }

    fn insert_before(&mut self, parent: Id, child: Id, before: Id) {
        self.detach(child);
        self.get_mut(child).parent = Some(parent);
        let kids = &mut self.get_mut(parent).children;
        let at = kids.iter().position(|&c| c == before).unwrap_or(kids.len());
        kids.insert(at, child);
        self.touch(parent);
        self.touch(child);
    }

    /// A node and everything under it, gone for good.
    fn drop_subtree(&mut self, id: Id) {
        self.detach(id);
        let mut stack = vec![id];
        let mut gone = HashSet::new();
        while let Some(n) = stack.pop() {
            let node = self.nodes[n].take().expect("a live node");
            // By key: retaining over the whole map was quadratic in a page's size.
            if node.runtime != 0 && self.by_runtime.get(&node.runtime) == Some(&n) {
                self.by_runtime.remove(&node.runtime);
                gone.insert(node.runtime);
            }
            stack.extend(node.children);
            self.free.push(n);
            self.freed.push(n);
        }
        if !gone.is_empty() {
            self.listening.retain(|(r, _)| !gone.contains(r));
        }
        self.version += 1;
    }

    fn node(&self, runtime: u64) -> Result<Id, String> {
        self.by_runtime
            .get(&runtime)
            .copied()
            .ok_or_else(|| format!("unknown node {runtime}"))
    }

    fn bind(&mut self, runtime: u64, id: Id) {
        self.get_mut(id).runtime = runtime;
        self.by_runtime.insert(runtime, id);
    }

    /// The node the runtime calls `runtime`.
    pub fn of_runtime(&self, runtime: u64) -> Option<Id> {
        self.by_runtime.get(&runtime).copied()
    }

    /// Apply commands written as JSON (a test, the wire format); returns
    /// how many changed the tree.
    pub fn apply(&mut self, ops: &[Json]) -> usize {
        let mut changed = 0;
        for json in ops {
            match Op::from_json(json).and_then(|op| self.apply_one(&op)) {
                Ok(true) => {
                    changed += 1;
                    self.version += 1;
                }
                Ok(false) => {}
                Err(why) => eprintln!("rustx-view: {why}: {json}"),
            }
        }
        changed
    }

    /// Apply the runtime's commands; returns how many changed the tree.
    pub fn apply_ops(&mut self, ops: &[Op]) -> usize {
        let mut changed = 0;
        for op in ops {
            match self.apply_one(op) {
                Ok(true) => {
                    changed += 1;
                    self.version += 1;
                }
                Ok(false) => {}
                Err(why) => eprintln!("rustx-view: {why}: {op}"),
            }
        }
        changed
    }

    fn apply_one(&mut self, op: &Op) -> Result<bool, String> {
        match op {
            Op::Element { node, tag } => {
                let id = self.make(&tag.to_ascii_lowercase(), "");
                self.bind(*node, id);
            }
            Op::Text { node, text } => {
                let id = self.make("", text);
                self.bind(*node, id);
            }
            Op::By { node, id: element } => {
                let id = self
                    .by_id(element)
                    .ok_or_else(|| format!("no element #{element}"))?;
                self.bind(*node, id);
            }
            Op::SetText { node, text } | Op::SetData { node, text } => {
                let id = self.node(*node)?;
                if self.get(id).is_text() {
                    self.get_mut(id).text = text.clone();
                    self.touch(id);
                } else {
                    for c in self.get(id).children.clone() {
                        self.drop_subtree(c);
                    }
                    let t = self.make("", text);
                    self.append(id, t);
                }
                if self.get(id).tag == "title" {
                    self.title = Some(text.clone());
                }
                let parent_tag = self.get(id).parent.map(|p| self.get(p).tag.clone());
                if self.get(id).tag == "style" || parent_tag.as_deref() == Some("style") {
                    self.styles_changed = true;
                }
            }
            Op::SetAttribute { node, name, value } => {
                let id = self.node(*node)?;
                let attrs = &mut self.get_mut(id).attrs;
                attrs.retain(|(n, _)| n != name);
                attrs.push((name.clone(), value.clone()));
                self.touch(id);
            }
            Op::SetProperty {
                node, name, value, ..
            } => {
                let id = self.node(*node)?;
                let attrs = &mut self.get_mut(id).attrs;
                attrs.retain(|(n, _)| n != name);
                match value {
                    Property::Flag(false) => {}
                    Property::Flag(true) => attrs.push((name.clone(), String::new())),
                    Property::Text(text) => attrs.push((name.clone(), text.clone())),
                }
                self.touch(id);
            }
            Op::RemoveAttribute { node, name } => {
                let id = self.node(*node)?;
                self.get_mut(id).attrs.retain(|(n, _)| n != name);
                self.touch(id);
            }
            Op::Append { parent, child } => {
                let (parent, child) = (self.node(*parent)?, self.node(*child)?);
                self.append(parent, child);
                if self.get(child).tag == "style" || self.get(parent).tag == "style" {
                    self.styles_changed = true;
                }
            }
            Op::InsertBefore {
                parent,
                child,
                before,
            } => {
                let (parent, child) = (self.node(*parent)?, self.node(*child)?);
                match before.and_then(|b| self.by_runtime.get(&b).copied()) {
                    Some(before) => self.insert_before(parent, child, before),
                    None => self.append(parent, child),
                }
            }
            Op::Remove { node } => {
                let Ok(id) = self.node(*node) else {
                    return Ok(false);
                };
                self.drop_subtree(id);
            }
            Op::Detach { node } => {
                let Ok(id) = self.node(*node) else {
                    return Ok(false);
                };
                self.detach(id);
            }
            Op::Listen { node, kind } => {
                self.listening.insert((*node, kind.clone()));
                return Ok(false);
            }
            // npm components need a JavaScript engine: this one has none.
            Op::Mount { .. } | Op::Unmount { .. } => {
                eprintln!(
                    "rustx-view: an npm component was mounted, and this engine runs no JavaScript (build with the `js` feature and the Blitz engine)"
                );
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The nearest node at or above `id` that listens for `event`.
    pub fn listener(&self, mut id: Id, event: &str) -> Option<(Id, u64)> {
        loop {
            let node = self.get(id);
            if node.runtime != 0 && self.listening.contains(&(node.runtime, event.to_string())) {
                return Some((id, node.runtime));
            }
            id = node.parent?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn commands_build_and_change_the_tree() {
        let mut t = Tree::new(&["app".into()]);
        t.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "button"]),
            json!(["tx", 3, "0"]),
            json!(["ap", 2, 3]),
            json!(["ap", 1, 2]),
            json!(["sa", 2, "style", "color:red"]),
            json!(["on", 2, "click"]),
            json!(["st", 3, "1"]),
        ]);
        let button = t.of_runtime(2).unwrap();
        assert_eq!(t.get(button).attr("style"), Some("color:red"));
        assert_eq!(t.get(t.of_runtime(3).unwrap()).text, "1");
        assert_eq!(
            t.listener(t.of_runtime(3).unwrap(), "click"),
            Some((button, 2))
        );
        t.apply(&[json!(["rm", 2])]);
        assert!(t.of_runtime(3).is_none());
        assert!(t.get(t.of_runtime(1).unwrap()).children.is_empty());
    }

    #[test]
    fn a_freed_slot_is_reported_before_it_is_reused() {
        let mut t = Tree::new(&["app".into()]);
        t.apply(&[
            json!(["by", 1, "app"]),
            json!(["el", 2, "div"]),
            json!(["ap", 1, 2]),
        ]);
        let old = t.of_runtime(2).unwrap();
        t.freed.clear();
        t.apply(&[json!(["rm", 2]), json!(["el", 3, "p"])]);
        assert!(t.freed.contains(&old));
    }
}

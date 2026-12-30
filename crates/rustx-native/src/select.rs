//! The list a `<select>` of the runtime opens.
//!
//! Blitz draws no `<select>`. For one the page's script made, `js/dom.js`
//! shows the chosen option and opens a list; the runtime's never reach the
//! script, so the same list is built here, out of document nodes styled by
//! the user-agent sheet (`ua.rs`, `[data-rustx-select-list]`). A press on
//! the field opens it, a click on an option picks it (`input`, then
//! `change`, as a browser fires them), Escape or a press elsewhere closes it.

use blitz_dom::{Document as _, DocumentMutator, NodeId, local_name};
use serde_json::json;

use crate::apply::{ADOPTED_BASE, NativeDoc, attr_name, qual};

/// An open list: its field, its node, and which option each row stands for.
pub(crate) struct OpenList {
    select: NodeId,
    list: NodeId,
    rows: Vec<(NodeId, NodeId)>,
}

/// What the person did, collected during a dispatch and acted on after it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Gesture {
    Press(NodeId),
    Click(NodeId),
    Escape,
}

impl NativeDoc {
    /// A `<select>` of the runtime (not the script's, which `js/dom.js`
    /// serves) at or above `node`, single, not disabled.
    fn runtime_select(&self, node: NodeId) -> Option<NodeId> {
        let doc = self.html.inner();
        let mut at = Some(node);
        while let Some(n) = at.and_then(|n| doc.get_node(n)) {
            if n.data.is_element_with_tag_name(&local_name!("select")) {
                let ours = self.rids.get(&n.id).is_some_and(|id| *id < ADOPTED_BASE);
                let single = n.attr(local_name!("multiple")).is_none();
                let enabled = n.attr(local_name!("disabled")).is_none();
                return (ours && single && enabled).then_some(n.id);
            }
            at = n.parent;
        }
        None
    }

    fn inside(&self, node: NodeId, ancestor: NodeId) -> bool {
        let doc = self.html.inner();
        let mut at = Some(node);
        while let Some(n) = at {
            if n == ancestor {
                return true;
            }
            at = doc.get_node(n).and_then(|n| n.parent);
        }
        false
    }

    /// Act on what happened during the last dispatch.
    pub(crate) fn select_gestures(&mut self, gestures: Vec<Gesture>) {
        for gesture in gestures {
            match gesture {
                Gesture::Escape => self.close_list(),
                Gesture::Press(target) => {
                    if let Some(open) = &self.open_list
                        && self.inside(target, open.list)
                    {
                        continue;
                    }
                    let was = self.open_list.as_ref().map(|open| open.select);
                    self.close_list();
                    if let Some(select) = self.runtime_select(target)
                        && was != Some(select)
                    {
                        self.open_list(select);
                    }
                }
                Gesture::Click(target) => {
                    let Some(open) = &self.open_list else {
                        continue;
                    };
                    let doc = self.html.inner();
                    let mut at = Some(target);
                    let mut row = None;
                    while let Some(n) = at {
                        if let Some((_, option)) = open.rows.iter().find(|(r, _)| *r == n) {
                            row = Some(*option);
                            break;
                        }
                        at = doc.get_node(n).and_then(|n| n.parent);
                    }
                    drop(doc);
                    if let Some(option) = row {
                        let select = open.select;
                        self.close_list();
                        self.pick(select, option);
                    }
                }
            }
        }
    }

    fn options(&self, select: NodeId) -> Vec<NodeId> {
        let doc = self.html.inner();
        let mut out = Vec::new();
        let Some(node) = doc.get_node(select) else {
            return out;
        };
        for child in &node.children {
            let Some(c) = doc.get_node(*child) else {
                continue;
            };
            if c.data.is_element_with_tag_name(&local_name!("option")) {
                out.push(*child);
            } else if c.data.is_element_with_tag_name(&local_name!("optgroup")) {
                out.extend(c.children.iter().copied().filter(|g| {
                    doc.get_node(*g)
                        .is_some_and(|g| g.data.is_element_with_tag_name(&local_name!("option")))
                }));
            }
        }
        out
    }

    fn open_list(&mut self, select: NodeId) {
        let options = self.options(select);
        let (rect, height, body, rows) = {
            let doc = self.html.inner();
            let Some(rect) = doc.get_client_bounding_rect(select) else {
                return;
            };
            let viewport = doc.viewport();
            let height = viewport.window_size.1 as f64 / viewport.scale() as f64;
            let Some(body) = doc.find_body_node().map(|b| b.id) else {
                return;
            };
            let rows: Vec<(NodeId, String, bool, bool)> = options
                .iter()
                .filter_map(|o| {
                    let n = doc.get_node(*o)?;
                    let label = n
                        .attr(local_name!("label"))
                        .map(str::to_string)
                        .unwrap_or_else(|| n.text_content().trim().to_string());
                    let chosen = n
                        .attr(blitz_dom::LocalName::from("data-rustx-shown"))
                        .is_some();
                    let disabled = n.attr(local_name!("disabled")).is_some();
                    Some((*o, label, chosen, disabled))
                })
                .collect();
            (rect, height, body, rows)
        };
        let below = height - (rect.y + rect.height);
        let place = if below >= 160.0 || below >= rect.y {
            format!(
                "top:{}px;max-height:{}px",
                rect.y + rect.height + 4.0,
                (below - 12.0).max(120.0)
            )
        } else {
            format!(
                "bottom:{}px;max-height:{}px",
                height - rect.y + 4.0,
                (rect.y - 12.0).max(120.0)
            )
        };
        let style = format!(
            "position:fixed;left:{}px;min-width:{}px;{place}",
            rect.x, rect.width
        );
        let mut made = Vec::new();
        let list = {
            let mut doc = self.html.inner_mut();
            let mut m = DocumentMutator::new(&mut doc);
            let list = m.create_element(qual("div", false), Vec::new());
            m.set_attribute(list, attr_name("data-rustx-select-list"), "");
            m.set_attribute(list, attr_name("role"), "listbox");
            m.set_attribute(list, attr_name("style"), &style);
            for (option, label, chosen, disabled) in rows {
                let row = m.create_element(qual("div", false), Vec::new());
                m.set_attribute(row, attr_name("data-rustx-option"), "");
                m.set_attribute(row, attr_name("role"), "option");
                if chosen {
                    m.set_attribute(row, attr_name("aria-selected"), "true");
                }
                if disabled {
                    m.set_attribute(row, attr_name("aria-disabled"), "true");
                } else {
                    made.push((row, option));
                }
                let text = m.create_text_node(&label);
                m.append_children(row, &[text]);
                m.append_children(list, &[row]);
            }
            m.append_children(body, &[list]);
            list
        };
        self.open_list = Some(super::select::OpenList {
            select,
            list,
            rows: made,
        });
    }

    pub(crate) fn close_list(&mut self) {
        if let Some(open) = self.open_list.take() {
            DocumentMutator::new(&mut self.html.inner_mut()).remove_and_drop_node(open.list);
        }
    }

    /// The person chose `option`: the field takes its value, and the page
    /// hears `input` then `change`.
    fn pick(&mut self, select: NodeId, option: NodeId) {
        let value = {
            let doc = self.html.inner();
            let Some(n) = doc.get_node(option) else {
                return;
            };
            n.attr(local_name!("value"))
                .map(str::to_string)
                .unwrap_or_else(|| n.text_content())
        };
        let options = self.options(select);
        {
            let mut doc = self.html.inner_mut();
            let mut m = DocumentMutator::new(&mut doc);
            for o in options {
                m.clear_attribute(o, attr_name("selected"));
            }
            m.set_attribute(select, attr_name("value"), &value);
        }
        self.mark_select(select);
        for kind in ["input", "change"] {
            self.fire_from_script(select, kind, true, json!({}));
            let fired = std::mem::take(&mut self.fired);
            let now = crate::events::route(self, fired);
            crate::events::send(now);
        }
    }
}

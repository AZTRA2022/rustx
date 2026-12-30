//! The commands the runtime writes for the engine to carry out on the page.
//!
//! In process they stay typed: building a JSON value per command and
//! reading it back cost a fifth to two fifths of mounting 10,000 rows on
//! the native engine (`crates/rustx-native/tests/ops_cost.rs`). The JSON
//! shape (`["el", id, tag]`) remains the wire format for the page's own
//! JavaScript, for the view engine and for anything outside the process:
//! [`Op::to_json`] and [`Op::from_json`] convert both ways.

use serde_json::{Value as Json, json};

/// A live property's value: `value` is text, `checked` a flag.
#[derive(Debug, Clone, PartialEq)]
pub enum Property {
    Text(String),
    Flag(bool),
}

/// One command. `node` is the id the runtime gave the node.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// `["by", node, id]`: the page's element with this `id`.
    By { node: u64, id: String },
    /// `["el", node, tag]`: a new element.
    Element { node: u64, tag: String },
    /// `["tx", node, text]`: a new text node.
    Text { node: u64, text: String },
    /// `["st", node, text]`: `textContent`.
    SetText { node: u64, text: String },
    /// `["sa", node, name, value]`.
    SetAttribute {
        node: u64,
        name: String,
        value: String,
    },
    /// `["ra", node, name]`.
    RemoveAttribute { node: u64, name: String },
    /// `["sp", node, name, value, ack]`: `ack` is the last input of this
    /// field the runtime had handled when it wrote the value.
    SetProperty {
        node: u64,
        name: String,
        value: Property,
        ack: u64,
    },
    /// `["ap", parent, child]`.
    Append { parent: u64, child: u64 },
    /// `["ib", parent, child, before]`, `before` null to append.
    InsertBefore {
        parent: u64,
        child: u64,
        before: Option<u64>,
    },
    /// `["rm", node]`: gone for good.
    Remove { node: u64 },
    /// `["dt", node]`: out of the tree, kept (the page's script).
    Detach { node: u64 },
    /// `["td", node, text]`: a text node's data (the page's script).
    SetData { node: u64, text: String },
    /// `["on", node, kind]`: tell the runtime about `kind` events here.
    Listen { node: u64, kind: String },
    /// `["fm", node, component, props, children]`: a JavaScript component
    /// mounted in `node`.
    Mount {
        node: u64,
        component: String,
        props: Json,
        children: Json,
    },
    /// `["fu", node]`.
    Unmount { node: u64 },
}

impl Op {
    /// The JSON command, as the page's interpreter reads it.
    pub fn to_json(&self) -> Json {
        match self {
            Op::By { node, id } => json!(["by", node, id]),
            Op::Element { node, tag } => json!(["el", node, tag]),
            Op::Text { node, text } => json!(["tx", node, text]),
            Op::SetText { node, text } => json!(["st", node, text]),
            Op::SetAttribute { node, name, value } => json!(["sa", node, name, value]),
            Op::RemoveAttribute { node, name } => json!(["ra", node, name]),
            Op::SetProperty {
                node,
                name,
                value: Property::Text(text),
                ack,
            } => json!(["sp", node, name, text, ack]),
            Op::SetProperty {
                node,
                name,
                value: Property::Flag(whether),
                ack,
            } => json!(["sp", node, name, whether, ack]),
            Op::Append { parent, child } => json!(["ap", parent, child]),
            Op::InsertBefore {
                parent,
                child,
                before,
            } => json!(["ib", parent, child, before]),
            Op::Remove { node } => json!(["rm", node]),
            Op::Detach { node } => json!(["dt", node]),
            Op::SetData { node, text } => json!(["td", node, text]),
            Op::Listen { node, kind } => json!(["on", node, kind]),
            Op::Mount {
                node,
                component,
                props,
                children,
            } => json!(["fm", node, component, props, children]),
            Op::Unmount { node } => json!(["fu", node]),
        }
    }

    /// Read a JSON command. A missing or mistyped field is an error that
    /// names the command, except where the interpreter has always been
    /// lenient: a missing string is empty, a non-string attribute or
    /// property value is its JSON text.
    pub fn from_json(op: &Json) -> Result<Op, String> {
        let verb = op.get(0).and_then(Json::as_str).ok_or("not a command")?;
        let id = |at: usize| {
            op.get(at)
                .and_then(Json::as_u64)
                .ok_or_else(|| format!("`{verb}` without a node id"))
        };
        let text = |at: usize| op.get(at).and_then(Json::as_str).unwrap_or("").to_string();
        let any_text = |at: usize| match op.get(at) {
            Some(Json::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
        Ok(match verb {
            "by" => Op::By {
                node: id(1)?,
                id: text(2),
            },
            "el" => Op::Element {
                node: id(1)?,
                tag: text(2),
            },
            "tx" => Op::Text {
                node: id(1)?,
                text: text(2),
            },
            "st" => Op::SetText {
                node: id(1)?,
                text: text(2),
            },
            "sa" => Op::SetAttribute {
                node: id(1)?,
                name: text(2),
                value: any_text(3),
            },
            "ra" => Op::RemoveAttribute {
                node: id(1)?,
                name: text(2),
            },
            "sp" => Op::SetProperty {
                node: id(1)?,
                name: text(2),
                value: match op.get(3) {
                    Some(Json::Bool(whether)) => Property::Flag(*whether),
                    _ => Property::Text(any_text(3)),
                },
                ack: op.get(4).and_then(Json::as_u64).unwrap_or(0),
            },
            "ap" => Op::Append {
                parent: id(1)?,
                child: id(2)?,
            },
            "ib" => Op::InsertBefore {
                parent: id(1)?,
                child: id(2)?,
                before: match op.get(3) {
                    Some(Json::Null) | None => None,
                    Some(_) => Some(id(3)?),
                },
            },
            "rm" => Op::Remove { node: id(1)? },
            "dt" => Op::Detach { node: id(1)? },
            "td" => Op::SetData {
                node: id(1)?,
                text: text(2),
            },
            "on" => Op::Listen {
                node: id(1)?,
                kind: text(2),
            },
            "fm" => Op::Mount {
                node: id(1)?,
                component: text(2),
                props: op.get(3).cloned().unwrap_or(Json::Null),
                children: op.get(4).cloned().unwrap_or(Json::Null),
            },
            "fu" => Op::Unmount { node: id(1)? },
            other => return Err(format!("unknown command `{other}`")),
        })
    }
}

impl std::fmt::Display for Op {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.to_json().fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_comes_back_from_its_json() {
        let all = [
            Op::By {
                node: 1,
                id: "app".into(),
            },
            Op::Element {
                node: 2,
                tag: "div".into(),
            },
            Op::Text {
                node: 3,
                text: "hi".into(),
            },
            Op::SetText {
                node: 2,
                text: "x".into(),
            },
            Op::SetAttribute {
                node: 2,
                name: "class".into(),
                value: "a".into(),
            },
            Op::RemoveAttribute {
                node: 2,
                name: "class".into(),
            },
            Op::SetProperty {
                node: 2,
                name: "value".into(),
                value: Property::Text("v".into()),
                ack: 4,
            },
            Op::SetProperty {
                node: 2,
                name: "checked".into(),
                value: Property::Flag(true),
                ack: 0,
            },
            Op::Append {
                parent: 1,
                child: 2,
            },
            Op::InsertBefore {
                parent: 1,
                child: 3,
                before: Some(2),
            },
            Op::InsertBefore {
                parent: 1,
                child: 3,
                before: None,
            },
            Op::Remove { node: 3 },
            Op::Detach { node: 3 },
            Op::SetData {
                node: 3,
                text: "t".into(),
            },
            Op::Listen {
                node: 2,
                kind: "click".into(),
            },
            Op::Mount {
                node: 2,
                component: "Chart".into(),
                props: json!({"a": 1}),
                children: Json::Null,
            },
            Op::Unmount { node: 2 },
        ];
        for op in all {
            assert_eq!(Op::from_json(&op.to_json()), Ok(op.clone()), "{op}");
        }
    }

    #[test]
    fn a_broken_command_is_refused_by_name() {
        assert_eq!(
            Op::from_json(&json!(["zz", 1])),
            Err("unknown command `zz`".into())
        );
        assert_eq!(
            Op::from_json(&json!(["ap", 1])),
            Err("`ap` without a node id".into())
        );
        assert!(Op::from_json(&json!(42)).is_err());
    }
}

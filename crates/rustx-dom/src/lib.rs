//! The tree a `rustx` component returns.
//!
//! It is deliberately the smallest thing that can describe a user
//! interface: a tag, a piece of text, a list of siblings, or nothing. The
//! compiler emits calls that build it and the engine walks it to touch the
//! DOM, so it sits in its own crate — the compiler must not depend on an engine,
//! and the engine must not depend on a parser.

pub mod carried;
pub mod diff;
mod element;
mod list;
pub mod route;
pub mod state;
pub mod store;
pub mod value;

pub use element::{
    AttributeValue, Callback, Element, Event, ForeignChild, ForeignNode, Handler, IntoElement,
    IntoForeignChild, Key, TagElement, into_element, into_foreign_child, take_prevented,
    take_stopped, taking_an_event,
};
pub use list::{OVERSCAN, virtual_list};
pub use value::Value;

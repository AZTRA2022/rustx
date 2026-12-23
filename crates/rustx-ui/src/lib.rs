//! rustx's native components, drawn by rustx's own engine (`rustx-view`)
//! with no JavaScript. The first is the rich text editor that replaces
//! TipTap: its document and commands live here, in plain Rust with no
//! dependency, so they are tested without a window; `rustx-view` draws
//! the document and sends it the keyboard.

pub mod editor;

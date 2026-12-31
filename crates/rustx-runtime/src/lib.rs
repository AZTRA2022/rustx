//! The rustx runtime: what every engine shares.
//!
//! The application's Rust code runs on the thread that owns the window.
//! What the code writes to the DOM is a list of commands, taken once per
//! frame by the engine that draws (see [`engine`]); what comes back is an
//! event, addressed to the node the runtime built. See [`dom`] and
//! [`protocol`].
#![allow(clippy::type_complexity)]

mod app;
pub mod assets;
pub mod base;
pub mod dom;
pub mod dropped;
pub mod engine;
mod error;
pub mod files;
pub mod foreign;
pub mod frame;
pub mod host;
pub mod mount;
pub mod op;
pub mod panics;
pub mod pictures;
pub mod protocol;
pub mod render;
mod renderer;
pub mod router;
pub mod runtime;
pub mod style;
pub mod task;
pub mod tree;
mod value;
pub mod watchdog;
pub mod window;

pub use app::{App, AppConfig, Bootstrap, bootstrap};
pub use dom::{Document, DomError, Node};
pub use error::EngineError;
pub use frame::{PostError, Poster, on_frame, poster};
pub use mount::{mount, mount_at_id};
pub use op::{Op, Property};
pub use renderer::{
    NativeFuture, inject, natives_script, on_context_created, register_async_native,
    register_native, restrict_natives,
};
pub use value::{NativeError, Value};

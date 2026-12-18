//! The seam between the rustx runtime and what draws it.
//!
//! The runtime (render, diff, router, state, tasks) writes the page as the
//! commands of `dom.rs` and is told what happened through `mount::dispatch`.
//! The webview host (`host.rs`) carries both across a process boundary as
//! JSON; another engine, such as the native one of `rustx-native`, drives
//! them in process through this module. Nothing here changes what the
//! webview host does.

use std::convert::Infallible;
use std::sync::OnceLock;

use crate::host::{Config, Hooks, HostError};

/// An engine that runs the window instead of the webview host.
pub type Runner = fn(Config, Hooks) -> Result<Infallible, HostError>;

static RUNNER: OnceLock<Runner> = OnceLock::new();
static WAKER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Install another engine. `App::run` uses it when `RUSTX_ENGINE` is not
/// `webview`; the first one installed wins.
pub fn set_runner(runner: Runner) {
    let _ = RUNNER.set(runner);
}

/// The engine `App::run` should start, if not the webview.
pub(crate) fn runner() -> Option<Runner> {
    let asked = std::env::var("RUSTX_ENGINE").unwrap_or_default();
    if asked == "webview" {
        return None;
    }
    RUNNER.get().copied()
}

/// How a frame is asked for from any thread, for an engine whose loop is
/// not the webview host's.
pub fn set_waker(wake: impl Fn() + Send + Sync + 'static) {
    let _ = WAKER.set(Box::new(wake));
}

pub(crate) fn waker() -> Option<&'static (dyn Fn() + Send + Sync)> {
    WAKER.get().map(|b| b.as_ref())
}

/// The commands written since the last frame, in order (see `dom.rs` for
/// their shapes: `["el", id, tag]`, `["sa", id, name, value]`…).
pub fn take_ops() -> Vec<serde_json::Value> {
    crate::dom::take_op_list()
}

/// The document is there, with these element ids: mount what was mounted.
pub fn ready(ids: Vec<String>) {
    crate::dom::page_ready(ids);
    crate::render::remount();
    crate::host::wake();
}

/// A frame asked for is starting: an ask made from now on sends again.
pub fn frame_begun() {
    crate::host::frame_begun();
}

/// Something happened on node `node` (an id of the commands).
pub fn event(node: u64, name: &str, event: &crate::Value, seq: u64) {
    crate::mount::dispatch(node, name, event, seq);
    crate::host::wake();
}

/// The window is closing for good: take off what is mounted (so `Drop`s
/// run) and stop the async runtime. Once only.
pub fn shut_down() {
    crate::host::shut_down();
}

/// The user asked to close the window: tell the page, and say whether it may close.
pub fn close_requested() -> bool {
    crate::window::announce(crate::window::Event::CloseRequested);
    crate::window::may_close()
}

static WINDOW: OnceLock<Box<dyn Fn(crate::window::WindowOp) + Send + Sync>> = OnceLock::new();

/// What the engine does with the window's controls (`rustx::window::*`),
/// called from any thread: the engine hands it to its loop.
pub fn set_window_handler(handle: impl Fn(crate::window::WindowOp) + Send + Sync + 'static) {
    let _ = WINDOW.set(Box::new(handle));
}

pub(crate) fn window_handler() -> Option<&'static (dyn Fn(crate::window::WindowOp) + Send + Sync)> {
    WINDOW.get().map(|b| b.as_ref())
}

/// A library called a function it was given (`{"__rustx_cb": id}`), with
/// `args` as a JSON array: the closure runs now, on this thread.
pub fn callback(id: u64, args: &serde_json::Value) {
    let values: Vec<crate::Value> = args
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|a| crate::protocol::json_to_value(a, 0).ok())
                .collect()
        })
        .unwrap_or_default();
    crate::foreign::called(id, &values);
    crate::host::wake();
}

/// A message the page's JavaScript posted (`window.ipc.postMessage`), as the
/// webview's interpreter would: a call to a Rust function, a callback, an
/// error. What is not one of the engine's is ignored here.
pub fn page_message(body: &str) {
    use crate::protocol::{FromPage, decode};
    match decode(body) {
        Ok(FromPage::Call { id, name, args }) => crate::renderer::call_async(id, &name, &args),
        Ok(FromPage::Callback { id, args }) => {
            crate::foreign::called(id, &args);
            crate::host::wake();
        }
        Ok(FromPage::Error { message }) => {
            eprintln!("rustx: the page could not run a command: {message}")
        }
        Ok(FromPage::Title { title }) => crate::window::set_title(&title),
        _ => {}
    }
}

static SCRIPT: OnceLock<Box<dyn Fn(String) + Send + Sync>> = OnceLock::new();

/// What the engine does with a script for the page (the answer of an
/// asynchronous Rust function, `window.__rustx.settle(...)`), from any thread.
pub fn set_script_handler(run: impl Fn(String) + Send + Sync + 'static) {
    let _ = SCRIPT.set(Box::new(run));
}

pub(crate) fn script_handler() -> Option<&'static (dyn Fn(String) + Send + Sync)> {
    SCRIPT.get().map(|b| b.as_ref())
}

/// Call the application's synchronous Rust function `name` with `args` (a
/// JSON array), as the page's `window[name](...)` does: `{"ok": value}` or
/// `{"err": why}`.
pub fn call_native(name: &str, args: &serde_json::Value) -> serde_json::Value {
    let values: Vec<crate::Value> = args
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|a| crate::protocol::json_to_value(a, 0).ok())
                .collect()
        })
        .unwrap_or_default();
    match crate::renderer::call(name, &values) {
        Ok(v) => match crate::protocol::value_to_json(&v, 0) {
            Ok(json) => serde_json::json!({ "ok": json }),
            // Bytes have no JSON: only the webview engine carries them.
            Err(why) => serde_json::json!({ "err": why.to_string() }),
        },
        Err(why) => serde_json::json!({ "err": why }),
    }
}

//! A rustx window drawn by rustx itself.
//!
//! The rustx runtime is unchanged: it renders, diffs and writes the page as
//! the commands of `rustx_runtime::dom` (`el`, `tx`, `by`, `st`, `sa`, `ra`,
//! `sp`, `ap`, `ib`, `rm`, `on`, `fm`, `fu`). The webview host sends them to a
//! JavaScript interpreter in another process; this engine applies them in
//! process to a [`blitz_dom`] document (Stylo for CSS, Taffy for layout,
//! Parley for text), painted by Vello on the CPU into the window through
//! softbuffer. Events go back through `rustx_runtime::engine::event`, with the
//! same short record the interpreter builds, so a page cannot tell the
//! difference.
//!
//! Not here yet (docs/architecture/rendering-engine-evaluation.md, phases 3-5):
//! nodes React owns (`fm`/`fu`) and the JavaScript they need, canvas, and a
//! GPU renderer. A page that uses them stays on the webview (`RUSTX_ENGINE=webview`).
#![warn(missing_docs)]

mod apply;
#[cfg(feature = "audio")]
mod audio;
#[cfg(feature = "js")]
mod canvas;
mod damage;
mod events;
mod fonts;
pub mod headless;
mod host;
#[cfg(feature = "js")]
mod js;
mod latency;
#[cfg(all(feature = "media", not(windows)))]
mod media;
#[cfg(feature = "mem-trace")]
mod memtrace;
mod net;
mod page;
mod pictures;
mod print;
mod render;
mod select;
#[doc(hidden)]
pub mod testing;
// Canvas text and `measureText`: only scripts draw text this way.
#[cfg(feature = "js")]
mod text;
mod ua;
#[cfg(feature = "js")]
mod usermedia;
/// `<Viewport3D>`: a wgpu texture the application draws, shown in the page.
#[cfg(feature = "viewport3d")]
pub mod viewport3d;
#[doc(hidden)]
pub use net::Files;
/// The user-agent stylesheets a native window starts with (Blitz's, then rustx's).
pub use page::add_stylesheet;
pub use ua::sheets as user_agent_sheets;
#[cfg(feature = "webgl")]
mod webgl;
#[cfg(feature = "webgl")]
mod webgl_consts;
mod window;

pub use apply::NativeDoc;

/// A headless run's sandbox (`RUSTX_HEADLESS`): the data, config and state
/// folders and the working directory moved to a temporary folder. Done by
/// `install` too; `#[rustx::main]` does it first, before the application's
/// own code runs. Call it before the program starts threads.
pub fn headless_sandbox() {
    headless::sandbox();
}

/// Make `App::run` start this engine unless `RUSTX_ENGINE=webview`.
/// With `RUSTX_HEADLESS` set, no window: the page runs that script
/// ([`headless`]) and the process exits with its verdict.
pub fn install() {
    if std::env::var_os("RUSTX_HEADLESS").is_some() {
        headless::sandbox();
        rustx_runtime::engine::set_runner(headless::run);
    } else {
        rustx_runtime::engine::set_runner(host::run);
    }
}

/// A start-up step, for `--features mem-trace`.
#[inline]
pub(crate) fn mark(_step: &str) {
    #[cfg(feature = "mem-trace")]
    memtrace::mark(_step);
}

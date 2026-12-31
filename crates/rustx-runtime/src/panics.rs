//! The edge between Rust and C, where a panic may not pass.
//!
//! CEF calls into the engine through C function pointers. A panic that
//! unwinds across one of those is undefined behaviour — not a crash with a
//! backtrace, but whatever the C++ side happens to do with a stack it never
//! agreed to unwind. Every function CEF can call must therefore catch its
//! own panics and turn them into a message.
//!
//! The engine does not abort on one. A panic in an application callback is
//! a bug in that callback, and a framework whose first application drives
//! hardware has to stay on screen long enough to say so.

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Run `body`, and report rather than unwind if it panics.
pub(crate) fn contain(what: &str, body: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(body)).is_err() {
        eprintln!("rustx: {what} panicked; the engine carried on");
    }
}

thread_local! {
    /// This thread is inside [`quietly`]: a panic here is an answer, not news.
    static QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `body`, catching a panic without printing it.
///
/// For a library that answers "no" by panicking (wgpu with no adapter, a
/// texture of another device): the panic is the answer, and its message
/// on the terminal would read as a crash. Only this thread is quiet: a
/// panic elsewhere in the meantime is still printed, which swapping the
/// process's hook around the call did not do.
pub fn quietly<R>(body: impl FnOnce() -> R) -> std::thread::Result<R> {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !QUIET.with(std::cell::Cell::get) {
                before(info);
            }
        }));
    });
    let was = QUIET.with(|quiet| quiet.replace(true));
    let out = catch_unwind(AssertUnwindSafe(body));
    QUIET.with(|quiet| quiet.set(was));
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_quiet_panic_is_caught_and_the_value_comes_back() {
        assert!(super::quietly(|| panic!("no adapter")).is_err());
        assert_eq!(super::quietly(|| 4).ok(), Some(4));
    }
}

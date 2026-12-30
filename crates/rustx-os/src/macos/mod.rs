//! What macOS can do, and how.
//!
//! The same files as `windows/` and `linux/`, with the same function
//! names, so that what is above this directory never asks which
//! platform it is on. `clipboard.rs`, `notify.rs`, `autostart.rs`,
//! `instance.rs` and the camera list in `devices.rs` are real, each by
//! a tool or a mechanism macOS already ships: `pbcopy`/`pbpaste`,
//! `osascript`, a `LaunchAgent` plist, a Unix domain socket,
//! `system_profiler`. `dialog.rs` is real too, by the same door —
//! `osascript` saying `choose file`. `shortcut.rs` (Carbon's
//! `RegisterEventHotKey`), `tray.rs` (`NSStatusItem`), `window.rs`
//! (`NSWindow`), `record.rs` (`CGDisplayStream`) and `tasks.rs` (the Dock
//! menu) are written through `objc2` and `appkit.rs`, type-checked with
//! `cargo check --target x86_64-apple-darwin`, and have never run on a
//! Mac. Each says so at its top.

pub mod about;
mod appkit;
pub mod attention;
pub mod audio;
pub mod autostart;
pub mod bluetooth;
pub mod capture;
pub mod clipboard;
pub mod color;
pub mod devices;
pub mod dialog;
pub mod drag;
pub mod http;
pub mod instance;
pub mod menu;
pub mod net;
pub mod notify;
pub mod print;
pub mod record;
pub mod screen;
pub mod secret;
pub mod shell;
pub mod shortcut;
pub mod system;
pub mod terminal;
pub mod tray;
pub mod window;

pub mod tasks;

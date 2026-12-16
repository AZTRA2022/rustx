//! What Linux can do, and how.
//!
//! The same files as `windows/`, with the same function names, so that
//! what is above this directory never asks which platform it is on.
//! `clipboard.rs`, `notify.rs`, `autostart.rs`, `instance.rs`,
//! `dialog.rs` and the camera list in `devices.rs` are real — each by
//! a program or a file every desktop distribution already carries.
//! `window.rs` is real on X11 (and on Wayland through XWayland), by
//! this crate's own connection to the display server — compile-checked
//! only, never run; its own doc says what that means. `shortcut.rs` is
//! real on X11 (`XGrabKey`) and goes through the GlobalShortcuts portal on
//! Wayland (`shortcut_portal.rs`); `tray.rs` is a
//! `StatusNotifierItem` with its `dbusmenu` on the session bus.

pub mod about;
pub mod attention;
pub mod audio;
pub mod autostart;
pub mod bluetooth;
pub mod capture;
pub mod clipboard;
pub mod color;
pub mod devices;
pub mod dialog;
pub mod http;
pub mod instance;
pub mod menu;
pub mod net;
pub mod notify;
pub mod print;
pub mod screen;
pub mod secret;
pub mod shell;
// x11rb et zbus ne sont des dépendances que sous Linux : ce fichier ne
// se compile pas ailleurs, même en vérification croisée.
#[cfg(target_os = "linux")]
pub mod shortcut;
// x11rb et zbus ne sont des dépendances que sous Linux : ce fichier ne
// se compile pas ailleurs, même en vérification croisée.
#[cfg(target_os = "linux")]
pub mod shortcut_portal;
pub mod system;
pub mod terminal;
// x11rb et zbus ne sont des dépendances que sous Linux : ce fichier ne
// se compile pas ailleurs, même en vérification croisée.
#[cfg(target_os = "linux")]
pub mod tray;
pub mod window;

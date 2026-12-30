//! L'attention, sous Linux.
//!
//! # Vérifié à la compilation, jamais lancé
//!
//! `flash` est `_NET_WM_STATE_DEMANDS_ATTENTION`, par la connexion X11
//! de `window.rs` — compilé, jamais vu clignoter.
//!
//! # La progression et la pastille
//!
//! Avec la feature `tray` : `com.canonical.Unity.LauncherEntry`, un objet
//! D-Bus que ce processus publie (`launcher.rs`). Ubuntu (Dash to Dock),
//! Plasma, Plank et Latte les dessinent ; GNOME sans cette extension ne
//! dessine rien et ne le dit pas. Il faut une entrée `.desktop` installée
//! pour ce programme : sans elle, refusé. Sans la feature : refusé.

use crate::error::OsError;
use crate::window::Pane;

pub fn flash(pane: Pane) -> Result<(), OsError> {
    super::window::demand_attention(pane)
}

#[cfg(feature = "tray")]
pub fn progress(_pane: Pane, done: Option<f64>) -> Result<(), OsError> {
    super::launcher::show(|shown| shown.progress = done)
}

#[cfg(feature = "tray")]
pub fn badge(count: Option<u32>) -> Result<(), OsError> {
    super::launcher::show(|shown| shown.count = count)
}

#[cfg(not(feature = "tray"))]
pub fn progress(_pane: Pane, _done: Option<f64>) -> Result<(), OsError> {
    Err(OsError::Unsupported(
        "taskbar progress on Linux needs rustx-os's `tray` feature (a D-Bus LauncherEntry)",
    ))
}

#[cfg(not(feature = "tray"))]
pub fn badge(_count: Option<u32>) -> Result<(), OsError> {
    Err(OsError::Unsupported(
        "a badge on Linux needs rustx-os's `tray` feature (a D-Bus LauncherEntry)",
    ))
}

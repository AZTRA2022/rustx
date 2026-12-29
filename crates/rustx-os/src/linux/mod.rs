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
pub mod record;
pub mod screen;
pub mod secret;
pub mod shell;
// x11rb et zbus ne sont des dépendances que sous Linux : ce fichier ne
// se compile pas ailleurs, même en vérification croisée.
#[cfg(target_os = "linux")]
pub mod shortcut;
// x11rb et zbus ne sont des dépendances que sous Linux : ce fichier ne
// se compile pas ailleurs, même en vérification croisée.
#[cfg(all(target_os = "linux", feature = "shortcut-portal"))]
pub mod shortcut_portal;
// Built without `shortcut-portal`: no D-Bus (zbus) to reach the portal, so
// Wayland refuses and names the feature; X11 is unchanged.
#[cfg(all(target_os = "linux", not(feature = "shortcut-portal")))]
pub mod shortcut_portal {
    use crate::error::OsError;

    pub struct Portal;

    impl Portal {
        pub fn listen(_modifiers: u32, _key: u32, _keys: &str) -> Result<Self, OsError> {
            Err(super::without_feature(
                "a global shortcut under Wayland",
                "shortcut-portal",
            ))
        }

        pub fn pressed(&self) -> u64 {
            0
        }
    }
}
pub mod system;
pub mod terminal;
// x11rb et zbus ne sont des dépendances que sous Linux : ce fichier ne
// se compile pas ailleurs, même en vérification croisée.
#[cfg(all(target_os = "linux", feature = "tray"))]
pub mod tray;
// Built without `tray`: the icon is a D-Bus StatusNotifierItem, and zbus is
// 67 crates an application that shows none should not compile.
#[cfg(all(target_os = "linux", not(feature = "tray")))]
pub mod tray {
    use std::path::Path;

    use crate::error::OsError;
    use crate::notify::What;
    use crate::tray::Item;

    pub const AVAILABLE: bool = false;

    pub fn shown() -> usize {
        0
    }

    pub struct Icon;

    fn refused() -> OsError {
        super::without_feature("a system tray icon", "tray")
    }

    impl Icon {
        pub fn new(_icon: &Path, _tooltip: &str) -> Result<Self, OsError> {
            Err(refused())
        }

        pub fn menu(&self, _items: &[Item]) -> Result<(), OsError> {
            Err(refused())
        }

        pub fn clicked(&self) -> Option<String> {
            None
        }

        pub fn notify(&self, _what: &What) -> Result<(), OsError> {
            Err(refused())
        }
    }
}

/// What an application asked of a capability it did not compile in.
#[cfg(all(
    target_os = "linux",
    not(all(feature = "tray", feature = "shortcut-portal"))
))]
fn without_feature(what: &str, feature: &str) -> crate::error::OsError {
    crate::error::OsError::Platform(format!(
        "{what} needs rustx's `{feature}` feature: add `features = [\"{feature}\"]` to `rustx` in Cargo.toml"
    ))
}
pub mod window;

#[cfg(all(test, target_os = "linux", not(feature = "tray")))]
mod without_tray {
    #[test]
    fn a_tray_icon_without_the_feature_names_it() {
        let Err(refused) = super::tray::Icon::new(std::path::Path::new("icon.png"), "") else {
            panic!("a tray icon was made without the `tray` feature");
        };
        assert!(
            refused.to_string().contains("features = [\"tray\"]"),
            "{refused}"
        );
    }
}

/// No list of actions on the application's icon here yet: see
/// `docs/performance-roadmap.md` (F-MENU) for the macOS Dock menu and the
/// Linux `.desktop` actions.
pub mod tasks {
    use crate::error::OsError;

    pub const AVAILABLE: bool = false;

    pub fn offer(_: &[crate::tasks::Task]) -> Result<(), OsError> {
        Err(OsError::Unsupported(std::env::consts::OS))
    }

    pub fn clear() -> Result<(), OsError> {
        Ok(())
    }
}

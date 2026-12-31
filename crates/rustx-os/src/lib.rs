//! What a program needs from the machine.
//!
//! This is the layer that separates `rustx` from a faster Tauri: the
//! devices, the camera, the screen, recording. It knows nothing about
//! the DOM, nothing about the engine that draws and nothing about components — it is
//! hardware and the words for it, so that the engine above can stay
//! about drawing.
//!
//! # One directory per operating system
//!
//! ```text
//! clipboard.rs      the API a page sees: the types, the words, no platform
//! devices.rs        idem
//! windows/          clipboard.rs  devices.rs  media.rs  …
//! linux/            clipboard.rs  devices.rs  …
//! macos/            clipboard.rs  devices.rs  …
//! other/            whatever is neither of the three, until written
//! ```
//!
//! A capability is one file per platform, with the same function names
//! in each, and the module above it never asks which machine it is on.
//! So a capability arrives on a second platform by filling one file —
//! and the question "what is left to do on Linux?" is answered by
//! looking in `linux/`.
//!
//! Every capability is written for Windows. On Linux (run on X11 by
//! this repository's tests), the clipboard, notifications, autostart,
//! a single instance, file dialogs, the camera, screen capture and
//! recording, window control (`x11rb`), global shortcuts (`XGrabKey` on
//! X11, the GlobalShortcuts portal on Wayland behind `shortcut-portal`),
//! the tray (a `StatusNotifierItem` over D-Bus, behind `tray`) and the
//! icon's menu (`[Desktop Action]` groups) are real — by a program or a
//! file every desktop distribution has, or by a pure-Rust protocol crate.
//! On macOS the same list is written, by what macOS ships (`pbcopy`,
//! `osascript`, a `LaunchAgent` plist, a Unix socket) or through `objc2`
//! (AppKit, Carbon, CoreGraphics). The `objc2` parts are type-checked
//! for `x86_64-apple-darwin` and have never run on a Mac: each file
//! says so at its top, and none is to be trusted before it has.
//! Every platform that cannot do a capability refuses in a sentence
//! that names both the platform and the capability: a program that
//! builds everywhere and silently does nothing on two of the three is
//! worse than one that says where it stands. The tests compile
//! `linux/`, `macos/` and `other/` as well, on whatever machine they
//! run on, so that a change to the API above breaks them here rather
//! than on somebody else's machine three weeks later — which is also
//! why the files that need a type `std::os::unix` does not have on
//! Windows (both platforms' `instance.rs`) keep that part behind
//! `#[cfg(unix)]`, with a stand-in beside it for this machine's own
//! check to compile against.
//!
//! # One dependency per platform
//!
//! `windows`, Microsoft's own bindings, and only in this crate. The
//! design document asks for an existing crate wherever there is a good
//! one (§7.6), and hand-writing the COM vtables of Media Foundation is
//! precisely the work this project has no reason to redo. On Linux,
//! `x11rb`, for the same reason applied to the X11 protocol — and
//! because its connection is pure Rust, linking neither `libX11` nor
//! `libxcb`. On macOS, `objc2` alone, the crate winit itself uses there,
//! to send `AppKit` its messages. Nothing above this crate hears
//! about any of them.

// Every `unsafe` here says why it holds (`// SAFETY:`), and stays so.
#![warn(clippy::undocumented_unsafe_blocks)]

pub mod about;
pub mod attention;
pub mod audio;
pub mod autostart;
pub mod blocking;
pub mod bluetooth;
pub mod camera;
pub mod capture;
pub mod clipboard;
pub mod color;
pub mod data;
pub mod devices;
pub mod dialog;
pub mod drag;
// The `.desktop` text, written once (install, autostart, handlers, actions,
// and `rustx package`'s entries).
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
pub mod desktop_entry;
pub mod digest;
pub mod error;
pub mod install;
pub mod instance;
pub mod menu;
pub mod microphone;
pub mod net;
pub mod notify;
pub mod patience;
// Used by the Unix platforms. On Windows it is still compiled, because
// those platforms' modules are type-checked here (see
// `*_also_compiles` below) -- so it is reachable from the tests and
// from nowhere else, which is what the allow says.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) mod piped;
pub mod print;
pub mod record;
pub mod screen;
pub mod secret;
pub mod shell;
pub mod shortcut;
pub mod sound;
pub mod system;
pub mod tasks;
pub mod terminal;
pub mod tray;
pub mod unzip;
pub mod update;
pub mod window;

// One directory per operating system, and one file per capability
// inside it. Which one is compiled is the only place in this crate
// where a platform is named: everything above `platform` asks for a
// capability and is handed the one the machine has.
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod platform;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[path = "other/mod.rs"]
mod platform;

pub use error::OsError;

// The platforms that are not this one, compiled anyway when the tests
// run. They are ordinary Rust — no platform bindings — so a rename or a
// changed signature in the API above breaks them here, on whatever
// machine the tests are run on, instead of on somebody else's Linux or
// macOS three weeks later.
#[cfg(test)]
#[allow(dead_code)]
#[path = "other/mod.rs"]
mod elsewhere_also_compiles;
// Chacun sauf sur sa propre plateforme : la, c'est deja `platform`
// qui charge ces memes fichiers, et charger un fichier deux fois est
// une erreur pour clippy (`duplicate_mod`).
#[cfg(all(test, not(target_os = "linux")))]
#[allow(dead_code)]
#[path = "linux/mod.rs"]
mod linux_also_compiles;
#[cfg(all(test, not(target_os = "macos")))]
#[allow(dead_code)]
#[path = "macos/mod.rs"]
mod macos_also_compiles;

/// What asks the program's loop to look again: installed by the engine,
/// called when a tray click or a shortcut press lands, which a page reads
/// by asking (`clicked()`, `pressed()`) and would otherwise see only when
/// something else woke the window.
static WAKER: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Say how a tray click or a shortcut press asks for a frame.
pub fn set_waker(wake: fn()) {
    let _ = WAKER.set(wake);
}

pub(crate) fn woken() {
    if let Some(wake) = WAKER.get() {
        wake();
    }
}

/// Refuse, in a run with no window (`RUSTX_HEADLESS`: tests, CI), what
/// would change the machine it runs on: installing, removing, updating,
/// restarting. A test that clicks every button must not uninstall anything.
pub(crate) fn refuse_when_headless(what: &str) -> Result<(), error::OsError> {
    if std::env::var_os("RUSTX_HEADLESS").is_some() {
        eprintln!("rustx headless: would {what}");
        return Err(error::OsError::Failed(format!(
            "not in a headless run: {what}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_platform_that_cannot_do_it_says_which_platform_it_is() {
        // What a developer on whatever this crate calls "other" reads
        // today — neither Windows, Linux nor macOS, none of which are
        // `other/` any more: Linux's clipboard goes through
        // `wl-copy`/`xclip` and macOS's through `pbcopy`/`pbpaste`,
        // and both constants say `true`. The message names the
        // platform and the capability, because "unsupported" alone
        // sends the reader to the source.
        let refused = super::elsewhere_also_compiles::clipboard::text();
        let said = refused
            .expect_err("this platform refuses for now")
            .to_string();
        assert!(said.contains("the clipboard"), "got {said}");
        assert!(
            said.contains(std::env::consts::OS),
            "the platform is not named: {said}"
        );
        // `const`, donc l'assertion est constante : c'est voulu, elle
        // épingle la constante d'un fichier qu'on remplira un jour.
        #[allow(clippy::assertions_on_constants)]
        {
            assert!(
                !super::elsewhere_also_compiles::clipboard::AVAILABLE,
                "a platform that refuses must not say it is available"
            );
        }
    }
}

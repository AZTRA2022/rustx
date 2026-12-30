//! Dragging out of the window: files, text or a link, dropped into
//! another application — a file manager, an editor, a browser, the
//! desktop.
//!
//! The other half of the engine's `dropped`: there, files fall *into*
//! the window; here, the user grabs something in the page and lets go
//! of it somewhere else.
//!
//! ```no_run
//! use rustx_os::drag::{self, Drag};
//!
//! // In a pointer-down (or pointer-move) handler, while the button is held:
//! let dragging = drag::start(Drag::files(["/home/me/report.pdf"]))?;
//! // Later, from a task (never from the window's own thread):
//! // let outcome = dragging.wait()?;
//! # drop(dragging);
//! # Ok::<(), rustx_os::OsError>(())
//! ```
//!
//! # When to call it
//!
//! While a mouse button is held: from the handler of the press, or of
//! a move after the press (a few pixels of movement is what most
//! applications wait for before a drag begins). Every platform hands
//! the drag to the system from that held button, and the drag ends when
//! it is released. Called with no button held, [`start`] refuses.
//!
//! # What the other application receives
//!
//! | asked                | Linux X11 (XDND)                          | Windows                        | macOS                  |
//! |----------------------|-------------------------------------------|--------------------------------|------------------------|
//! | [`Drag::files`]      | `text/uri-list`, `text/plain` (the paths) | `CF_HDROP`, `CF_UNICODETEXT`   | file `NSURL`s          |
//! | [`Drag::url`]        | `text/uri-list`, `text/plain`             | `CF_UNICODETEXT`               | an `NSURL`             |
//! | [`Drag::text`]       | `text/plain`, `UTF8_STRING`               | `CF_UNICODETEXT`               | an `NSString`          |
//!
//! The action offered is always *copy*: the files stay where they are.
//!
//! # Per platform
//!
//! - Linux X11 (and XWayland): the XDND protocol, version 5, from this
//!   crate's own connection to the X server and its own hidden window
//!   — the X server lets any client be a drag source. The pointer is
//!   followed by reading it (`QueryPointer`) every few milliseconds
//!   rather than by grabbing it: the press that started the drag
//!   already gave the window's own connection the pointer, and no
//!   other connection can take it. Escape cancels. Tested here by
//!   `tests/drag_x11.rs`, against an XDND target window it creates.
//! - Linux Wayland (a native Wayland window): refused. A Wayland drag
//!   is `wl_data_device.start_drag` on the seat and the surface that
//!   the window's own client owns — winit's, which does not expose
//!   them. Running the program under XWayland (`WAYLAND_DISPLAY`
//!   unset) makes the drag work.
//! - Windows: `SHDoDragDrop` with a shell data object holding
//!   `CF_HDROP` and `CF_UNICODETEXT`, and the shell's default drop
//!   source. Blocks until the drop, as every Windows drag does: the
//!   [`Dragging`] it returns already knows the outcome. Type-checked,
//!   not yet run.
//! - macOS: `beginDraggingSessionWithItems:event:source:` on the
//!   window's view, from the current mouse event. Must be called on the
//!   main thread (where the native engine runs handlers). Type-checked,
//!   not yet run.
//!
//! # The window
//!
//! The native engine tells this module which window is its own
//! ([`attach`]) when the window is made, so [`start`] needs no handle.
//! [`start_from`] takes one, for a window this crate is handed another
//! way.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc;

use crate::error::OsError;
use crate::window::Pane;

/// What is dragged.
///
/// ```
/// use rustx_os::drag::Drag;
/// let files = Drag::files(["/tmp/a.txt", "/tmp/b.txt"]);
/// let text = Drag::text("Hello");
/// let link = Drag::url("https://example.com/");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drag {
    pub(crate) what: What,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum What {
    Files(Vec<PathBuf>),
    Text(String),
    Url(String),
}

impl Drag {
    /// Files (or folders), by path. Relative paths are taken from the
    /// current directory; each must exist when the drag starts.
    pub fn files<P: AsRef<Path>>(paths: impl IntoIterator<Item = P>) -> Self {
        Self {
            what: What::Files(
                paths
                    .into_iter()
                    .map(|p| p.as_ref().to_path_buf())
                    .collect(),
            ),
        }
    }

    /// Plain text.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            what: What::Text(text.into()),
        }
    }

    /// A link: `https://…`, `mailto:…`, any URL with a scheme.
    pub fn url(url: impl Into<String>) -> Self {
        Self {
            what: What::Url(url.into()),
        }
    }

    /// Check what was given, and make file paths absolute.
    pub(crate) fn checked(&self) -> Result<Self, OsError> {
        let what = match &self.what {
            What::Files(paths) => {
                if paths.is_empty() {
                    return Err(OsError::Failed(
                        "a drag of files needs at least one file".to_string(),
                    ));
                }
                let mut absolute = Vec::with_capacity(paths.len());
                for path in paths {
                    let full = std::path::absolute(path).map_err(|error| {
                        OsError::File(format!("{} cannot be dragged: {error}", path.display()))
                    })?;
                    if !full.exists() {
                        return Err(OsError::File(format!(
                            "{} cannot be dragged: there is no such file",
                            full.display()
                        )));
                    }
                    absolute.push(full);
                }
                What::Files(absolute)
            }
            What::Text(text) => What::Text(text.clone()),
            What::Url(url) => {
                if !has_scheme(url) {
                    return Err(OsError::Failed(format!(
                        "`{url}` is not a URL: a dragged link needs a scheme (`https:`, `file:`, …)"
                    )));
                }
                What::Url(url.clone())
            }
        };
        Ok(Self { what })
    }

    /// What the other application can ask for, by MIME type (and the
    /// X11 `UTF8_STRING`), with the bytes it gets. The first is the
    /// most precise.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(crate) fn offers(&self) -> Vec<(&'static str, Vec<u8>)> {
        let text = |t: &str| {
            vec![
                ("text/plain;charset=utf-8", t.as_bytes().to_vec()),
                ("UTF8_STRING", t.as_bytes().to_vec()),
                ("text/plain", t.as_bytes().to_vec()),
            ]
        };
        match &self.what {
            What::Files(paths) => {
                let mut offers = vec![("text/uri-list", uri_list(paths).into_bytes())];
                offers.extend(text(&self.plain()));
                offers
            }
            What::Url(url) => {
                let mut offers = vec![("text/uri-list", format!("{url}\r\n").into_bytes())];
                offers.extend(text(url));
                offers
            }
            What::Text(t) => text(t),
        }
    }

    /// As plain text: the paths one per line, the link, or the text.
    pub(crate) fn plain(&self) -> String {
        match &self.what {
            What::Files(paths) => paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("\n"),
            What::Text(t) | What::Url(t) => t.clone(),
        }
    }
}

fn has_scheme(url: &str) -> bool {
    match url.split_once(':') {
        Some((scheme, _)) => {
            scheme.len() > 1
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        }
        None => false,
    }
}

/// `file://` URIs, one per line, each ended by CRLF (RFC 2483).
pub(crate) fn uri_list(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| file_uri(p) + "\r\n").collect()
}

/// A path as a `file://` URI: every byte that is not unreserved or a
/// separator is percent-encoded, so a space or a non-UTF-8 name
/// survives. A Windows path `C:\a b` becomes `file:///C:/a%20b`.
pub(crate) fn file_uri(path: &Path) -> String {
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut uri = String::from("file://");
    if !bytes.starts_with(b"/") {
        uri.push('/');
    }
    for &b in bytes {
        match b {
            b'\\' if cfg!(windows) => uri.push('/'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(b as char)
            }
            b':' if cfg!(windows) => uri.push(':'),
            _ => uri.push_str(&format!("%{b:02X}")),
        }
    }
    uri
}

/// How a drag ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Outcome {
    /// Dropped on an application that took it.
    Dropped,
    /// Let go over nothing that takes it, refused, or cancelled
    /// (Escape).
    Cancelled,
}

/// A drag that has started. Dropping it does not stop the drag.
#[derive(Debug)]
pub struct Dragging {
    outcome: mpsc::Receiver<Result<Outcome, OsError>>,
}

impl Dragging {
    pub(crate) fn new() -> (mpsc::Sender<Result<Outcome, OsError>>, Self) {
        let (say, outcome) = mpsc::channel();
        (say, Self { outcome })
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn ended(outcome: Result<Outcome, OsError>) -> Self {
        let (say, dragging) = Self::new();
        let _ = say.send(outcome);
        dragging
    }

    /// Wait for the drop.
    ///
    /// Not from the window's own thread: on Linux and macOS the drag
    /// needs that thread's loop running to finish (a drop on the window
    /// itself, the end of the macOS session).
    pub fn wait(self) -> Result<Outcome, OsError> {
        self.outcome.recv().unwrap_or_else(|_| {
            Err(OsError::Failed(
                "the drag ended without saying how".to_string(),
            ))
        })
    }

    /// How it ended, if it has.
    pub fn outcome(&self) -> Option<Result<Outcome, OsError>> {
        self.outcome.try_recv().ok()
    }
}

/// The window the engine runs in: `None` for one this crate cannot
/// reach (a native Wayland window).
static WINDOW: Mutex<Option<Option<Pane>>> = Mutex::new(None);

/// Tell this module which window is the application's: called by the
/// engine when it makes its window. `None` is a window this crate
/// cannot reach (Wayland), so that [`start`] can say so.
#[doc(hidden)]
pub fn attach(pane: Option<Pane>) {
    *WINDOW.lock().unwrap_or_else(|p| p.into_inner()) = Some(pane);
}

/// Whether this platform can start a drag out of a window from this
/// code.
pub fn supported() -> bool {
    crate::platform::drag::AVAILABLE
}

/// Start dragging `drag` out of the application's window. Call it while
/// a mouse button is held (see the module's documentation).
///
/// ```no_run
/// use rustx_os::drag::{self, Drag};
/// drag::start(Drag::url("https://rustx.dev/"))?;
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn start(drag: Drag) -> Result<Dragging, OsError> {
    let window = *WINDOW.lock().unwrap_or_else(|p| p.into_inner());
    match window {
        Some(Some(pane)) => start_from(pane, drag),
        #[cfg(target_os = "linux")]
        Some(None) if crate::platform::wayland_drag::attached() => {
            crate::platform::wayland_drag::start(&drag.checked()?)
        }
        Some(None) => Err(OsError::Unsupported(
            "dragging out of a native Wayland window whose connection the engine did not \
             hand over (unset WAYLAND_DISPLAY to run under XWayland, where it works)",
        )),
        // No engine said which window: X11 needs none, the others refuse.
        None => start_from(Pane(0), drag),
    }
}

/// The engine's Wayland connection and its window's surface, for [`start`]
/// to drag out of a native Wayland window: called by the engine when it makes
/// its window, with raw-window-handle's pointers.
///
/// # Safety
///
/// `display` is a live `wl_display`, `surface` a live `wl_surface` made on
/// it, and both outlive the program's use of this module (the application's
/// window).
#[cfg(target_os = "linux")]
#[doc(hidden)]
pub unsafe fn attach_wayland(
    display: *mut std::ffi::c_void,
    surface: *mut std::ffi::c_void,
) -> Result<(), OsError> {
    // SAFETY: the caller's promise.
    unsafe { crate::platform::wayland_drag::attach(display, surface) }
}

/// [`start`], from a window named by its handle.
pub fn start_from(pane: Pane, drag: Drag) -> Result<Dragging, OsError> {
    let drag = drag.checked()?;
    crate::platform::drag::start(pane, &drag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_becomes_a_file_uri_with_its_odd_bytes_encoded() {
        assert_eq!(
            file_uri(Path::new("/home/a b/été #1.txt")),
            "file:///home/a%20b/%C3%A9t%C3%A9%20%231.txt"
        );
        assert_eq!(
            uri_list(&[PathBuf::from("/a"), PathBuf::from("/b")]),
            "file:///a\r\nfile:///b\r\n"
        );
    }

    #[test]
    fn files_are_offered_as_a_uri_list_first_and_as_their_paths() {
        let drag = Drag::files(["/x/y"]);
        let offers = drag.offers();
        assert_eq!(offers[0], ("text/uri-list", b"file:///x/y\r\n".to_vec()));
        assert!(offers.contains(&("text/plain", b"/x/y".to_vec())));
        let text = Drag::text("hé").offers();
        assert!(
            text.iter()
                .all(|(m, _)| m.starts_with("text/plain") || *m == "UTF8_STRING")
        );
    }

    #[test]
    fn what_cannot_be_dragged_is_refused_in_words() {
        let none = Drag::files(Vec::<PathBuf>::new()).checked().unwrap_err();
        assert!(none.to_string().contains("at least one file"), "{none}");
        let missing = Drag::files(["/no/such/file/here"]).checked().unwrap_err();
        assert!(missing.to_string().contains("no such file"), "{missing}");
        let url = Drag::url("example.com").checked().unwrap_err();
        assert!(url.to_string().contains("scheme"), "{url}");
        assert!(Drag::url("https://example.com/").checked().is_ok());
        assert!(Drag::url("mailto:a@b.c").checked().is_ok());
    }

    #[test]
    fn a_relative_file_is_made_absolute() {
        let here = std::env::current_dir().unwrap();
        let name = std::fs::read_dir(&here)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .file_name();
        let Drag {
            what: What::Files(paths),
        } = Drag::files([&name]).checked().unwrap()
        else {
            unreachable!()
        };
        assert_eq!(paths, vec![here.join(name)]);
    }
}

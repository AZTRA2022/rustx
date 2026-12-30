//! Dragging out of the window, on Linux: XDND, the X11 drag-and-drop
//! protocol (version 5), from this crate's own connection.
//!
//! # How, and why this way
//!
//! An X client becomes a drag source by owning the `XdndSelection`
//! selection and sending client messages to the window under the
//! pointer: `XdndEnter` once, `XdndPosition` as the pointer moves,
//! `XdndLeave` when it moves away, `XdndDrop` on release. The target
//! answers `XdndStatus` (and `XdndFinished` after the drop) and reads
//! the data with `ConvertSelection`, which this file answers.
//!
//! None of that has to be done by the connection that made the window:
//! an `XID` is valid for the whole server. So this file opens its own
//! connection and its own hidden window, which owns the selection and
//! receives the answers, on a thread of its own — the window's thread
//! goes back to its loop, which matters when the drop lands on the
//! window itself (winit is an XDND target).
//!
//! What a source normally also does, grab the pointer, cannot be done
//! from here: the press that began the drag gave the window's own
//! connection an implicit grab, and another connection's
//! `GrabPointer` is refused (`AlreadyGrabbed`). So the pointer is
//! read (`QueryPointer`) every few milliseconds instead, the release is
//! seen as the button leaving the mask, and Escape is read from the
//! keymap (`QueryKeymap`). What is lost is the cursor: it stays the
//! window's while the drag is on.
//!
//! # Tested
//!
//! `tests/drag_x11.rs` makes two windows on the real server, presses a
//! button with XTest over the first, starts a drag, moves into the
//! second (an XDND target written in the test) and releases: the target
//! reads the `text/uri-list` and the drag reports [`Outcome::Dropped`];
//! released over nothing it reports [`Outcome::Cancelled`].
//!
//! [`Outcome::Dropped`]: crate::drag::Outcome::Dropped
//! [`Outcome::Cancelled`]: crate::drag::Outcome::Cancelled

use crate::drag::{Drag, Dragging};
use crate::error::OsError;
use crate::window::Pane;

pub const AVAILABLE: bool = true;

/// The XDND version this file speaks.
const VERSION: u32 = 5;

/// The version both sides speak, or `None` when the target is too old
/// (before 3 the messages had another layout).
fn common_version(theirs: u32) -> Option<u32> {
    (theirs >= 3).then_some(theirs.min(VERSION))
}

/// `XdndEnter`'s second word: the version in the top byte, and bit 0
/// set when there are more than three types (read them from
/// `XdndTypeList`).
fn enter_flags(version: u32, types: usize) -> u32 {
    (version << 24) | u32::from(types > 3)
}

/// `XdndPosition`'s third word: the root coordinates, packed.
fn packed(x: i16, y: i16) -> u32 {
    ((x as u16 as u32) << 16) | (y as u16 as u32)
}

pub fn start(_pane: Pane, drag: &Drag) -> Result<Dragging, OsError> {
    real::start(drag)
}

#[cfg(target_os = "linux")]
mod real {
    use std::time::{Duration, Instant};

    use x11rb::connection::{Connection, RequestConnection as _};
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{
        Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask,
        KeyButMask, PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent,
        Timestamp, Window, WindowClass,
    };
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;
    use x11rb::{CURRENT_TIME, NONE};

    use super::{common_version, enter_flags, packed};
    use crate::drag::{Drag, Dragging, Outcome};
    use crate::error::OsError;

    x11rb::atom_manager! {
        Atoms: AtomsCookie {
            XdndAware,
            XdndProxy,
            XdndEnter,
            XdndPosition,
            XdndStatus,
            XdndLeave,
            XdndDrop,
            XdndFinished,
            XdndSelection,
            XdndActionCopy,
            XdndTypeList,
            TARGETS,
            ATOM,
            RUSTX_DRAG,
        }
    }

    /// How often the pointer is read: under a frame at 120 Hz.
    const TICK: Duration = Duration::from_millis(8);
    /// How long a target may take to say it is done after the drop.
    const FINISH: Duration = Duration::from_secs(10);
    /// How long a status is awaited at release before giving up on it.
    const LAST_STATUS: Duration = Duration::from_millis(500);
    /// Escape's keysym.
    const ESCAPE: u32 = 0xff1b;

    fn failed(what: &str, error: impl std::fmt::Display) -> OsError {
        OsError::Platform(format!("dragging out of the window: {what}: {error}"))
    }

    struct Source {
        link: RustConnection,
        root: Window,
        window: Window,
        atoms: Atoms,
        /// Each offer's atom and bytes.
        offers: Vec<(Atom, Vec<u8>)>,
        escape: Option<u8>,
        time: Timestamp,
        /// The largest property this server takes in one request.
        largest: usize,
    }

    /// The window under the pointer that takes drops: the one messages
    /// name, the one they are sent to (its proxy, if it has one), and
    /// the version both speak.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Target {
        window: Window,
        send_to: Window,
        version: u32,
    }

    pub fn start(drag: &Drag) -> Result<Dragging, OsError> {
        let display = std::env::var("DISPLAY").ok();
        let wayland = std::env::var("WAYLAND_DISPLAY").ok();
        crate::platform::window::reachable(display.as_deref(), wayland.as_deref()).map_err(
            |refused| match refused {
                OsError::Unsupported(_) => OsError::Unsupported(
                    "dragging out of the window on a Wayland session without XWayland",
                ),
                other => other,
            },
        )?;
        let (link, screen) =
            x11rb::connect(None).map_err(|e| failed("the X server could not be reached", e))?;
        let root = link.setup().roots[screen].root;
        let largest = link.maximum_request_bytes();
        let atoms = Atoms::new(&link)
            .map_err(|e| failed("atoms", e))?
            .reply()
            .map_err(|e| failed("atoms", e))?;

        // A drag is the held button's: without one there is nothing to
        // follow and nothing that would ever end it.
        let pointer = link
            .query_pointer(root)
            .map_err(|e| failed("the pointer", e))?
            .reply()
            .map_err(|e| failed("the pointer", e))?;
        if !held(pointer.mask) {
            return Err(OsError::Failed(
                "a drag starts while a mouse button is held: call drag::start from a \
                 pointer-down or pointer-move handler"
                    .to_string(),
            ));
        }

        let mut offers = Vec::new();
        for (mime, bytes) in drag.offers() {
            let atom = link
                .intern_atom(false, mime.as_bytes())
                .map_err(|e| failed("atoms", e))?
                .reply()
                .map_err(|e| failed("atoms", e))?
                .atom;
            offers.push((atom, bytes));
        }

        let window = link.generate_id().map_err(|e| failed("a window id", e))?;
        link.create_window(
            0,
            window,
            root,
            -10,
            -10,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::PROPERTY_CHANGE),
        )
        .map_err(|e| failed("its window", e))?
        .check()
        .map_err(|e| failed("its window", e))?;

        let mut source = Source {
            escape: escape_code(&link),
            time: CURRENT_TIME,
            link,
            root,
            window,
            atoms,
            offers,
            largest,
        };
        source.time = source.server_time()?;
        source
            .link
            .set_selection_owner(window, source.atoms.XdndSelection, source.time)
            .map_err(|e| failed("the selection", e))?;
        let owner = source
            .link
            .get_selection_owner(source.atoms.XdndSelection)
            .map_err(|e| failed("the selection", e))?
            .reply()
            .map_err(|e| failed("the selection", e))?
            .owner;
        if owner != window {
            return Err(OsError::Platform(
                "dragging out of the window: the X server did not give XdndSelection".to_string(),
            ));
        }
        let types: Vec<Atom> = source.offers.iter().map(|(a, _)| *a).collect();
        source
            .link
            .change_property32(
                PropMode::REPLACE,
                window,
                source.atoms.XdndTypeList,
                AtomEnum::ATOM,
                &types,
            )
            .map_err(|e| failed("its types", e))?;
        source.link.flush().map_err(|e| failed("flush", e))?;

        let (say, dragging) = Dragging::new();
        std::thread::Builder::new()
            .name("rustx drag".into())
            .spawn(move || {
                let outcome = source.run();
                let _ = source.link.destroy_window(source.window);
                let _ = source.link.flush();
                let _ = say.send(outcome);
            })
            .map_err(|e| failed("its thread", e))?;
        Ok(dragging)
    }

    fn held(mask: KeyButMask) -> bool {
        mask.intersects(KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3)
    }

    fn escape_code(link: &RustConnection) -> Option<u8> {
        let setup = link.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = link
            .get_keyboard_mapping(first, last - first + 1)
            .ok()?
            .reply()
            .ok()?;
        let per = usize::from(map.keysyms_per_keycode).max(1);
        let at = map.keysyms.chunks(per).position(|s| s.contains(&ESCAPE))?;
        Some(first + at as u8)
    }

    impl Source {
        /// A real server timestamp, read from the `PropertyNotify` of a
        /// property written for that: the selection's owner time and the
        /// messages' times have to be the server's, not `CurrentTime`,
        /// for the toolkits that compare them.
        fn server_time(&self) -> Result<Timestamp, OsError> {
            self.link
                .change_property8(
                    PropMode::APPEND,
                    self.window,
                    self.atoms.RUSTX_DRAG,
                    AtomEnum::STRING,
                    &[],
                )
                .map_err(|e| failed("a timestamp", e))?;
            self.link.flush().map_err(|e| failed("flush", e))?;
            let until = Instant::now() + Duration::from_secs(2);
            while Instant::now() < until {
                match self.link.poll_for_event() {
                    Ok(Some(Event::PropertyNotify(e))) if e.window == self.window => {
                        return Ok(e.time);
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => std::thread::sleep(Duration::from_millis(1)),
                    Err(e) => return Err(failed("a timestamp", e)),
                }
            }
            Err(OsError::Platform(
                "dragging out of the window: the X server sent no timestamp".to_string(),
            ))
        }

        fn run(&mut self) -> Result<Outcome, OsError> {
            let mut over: Option<Target> = None;
            let mut accepted = false;
            let mut waiting = false;
            let mut sent_at: Option<(i16, i16)> = None;
            loop {
                if let Some(end) = self.events(over, &mut accepted, &mut waiting)? {
                    return Ok(end);
                }
                let pointer = self
                    .link
                    .query_pointer(self.root)
                    .map_err(|e| failed("the pointer", e))?
                    .reply()
                    .map_err(|e| failed("the pointer", e))?;
                let (x, y) = (pointer.root_x, pointer.root_y);

                if self.escape_held()? {
                    if let Some(t) = over {
                        self.send(t, self.atoms.XdndLeave, [0; 4])?;
                    }
                    return Ok(Outcome::Cancelled);
                }

                if !held(pointer.mask) {
                    let Some(target) = over else {
                        return Ok(Outcome::Cancelled);
                    };
                    // Its answer to the last position may still be on its way.
                    let until = Instant::now() + LAST_STATUS;
                    while waiting && Instant::now() < until {
                        if let Some(end) = self.events(over, &mut accepted, &mut waiting)? {
                            return Ok(end);
                        }
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    if !accepted {
                        self.send(target, self.atoms.XdndLeave, [0; 4])?;
                        return Ok(Outcome::Cancelled);
                    }
                    self.send(target, self.atoms.XdndDrop, [0, self.time, 0, 0])?;
                    return self.finish(target);
                }

                let now = self.target_at(x, y)?;
                if now != over {
                    if let Some(old) = over {
                        self.send(old, self.atoms.XdndLeave, [0; 4])?;
                    }
                    if let Some(new) = now {
                        // The first three types; `XdndTypeList` has them all.
                        let kind = |i: usize| self.offers.get(i).map_or(NONE, |(a, _)| *a);
                        self.send(
                            new,
                            self.atoms.XdndEnter,
                            [
                                enter_flags(new.version, self.offers.len()),
                                kind(0),
                                kind(1),
                                kind(2),
                            ],
                        )?;
                    }
                    over = now;
                    accepted = false;
                    waiting = false;
                    sent_at = None;
                }
                if let Some(target) = over
                    && !waiting
                    && sent_at != Some((x, y))
                {
                    self.send(
                        target,
                        self.atoms.XdndPosition,
                        [0, packed(x, y), self.time, self.atoms.XdndActionCopy],
                    )?;
                    waiting = true;
                    sent_at = Some((x, y));
                }
                std::thread::sleep(TICK);
            }
        }

        /// After `XdndDrop`: serve the data until the target says it is
        /// done.
        fn finish(&mut self, target: Target) -> Result<Outcome, OsError> {
            let until = Instant::now() + FINISH;
            let mut served = false;
            while Instant::now() < until {
                match self.link.poll_for_event() {
                    Ok(Some(Event::ClientMessage(m)))
                        if m.type_ == self.atoms.XdndFinished
                            && m.data.as_data32()[0] == target.window =>
                    {
                        let words = m.data.as_data32();
                        // Version 5 says whether it took it; before, finishing was taking.
                        let took = target.version < 5 || words[1] & 1 == 1;
                        return Ok(if took {
                            Outcome::Dropped
                        } else {
                            Outcome::Cancelled
                        });
                    }
                    Ok(Some(Event::SelectionRequest(r))) => {
                        served |= self.serve(&r)?;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => std::thread::sleep(Duration::from_millis(2)),
                    Err(e) => return Err(failed("the connection", e)),
                }
            }
            if served {
                // It read the data and never said so: it was dropped.
                Ok(Outcome::Dropped)
            } else {
                Err(OsError::Failed(format!(
                    "the drop target (window 0x{:x}) neither read the data nor said it was done \
                     within {} seconds",
                    target.window,
                    FINISH.as_secs()
                )))
            }
        }

        /// What arrived: statuses, requests for the data, the selection
        /// taken away. `Some` when that ends the drag.
        fn events(
            &mut self,
            over: Option<Target>,
            accepted: &mut bool,
            waiting: &mut bool,
        ) -> Result<Option<Outcome>, OsError> {
            loop {
                let event = self
                    .link
                    .poll_for_event()
                    .map_err(|e| failed("the connection", e))?;
                match event {
                    None => return Ok(None),
                    Some(Event::ClientMessage(m)) if m.type_ == self.atoms.XdndStatus => {
                        let words = m.data.as_data32();
                        if over.is_some_and(|t| t.window == words[0]) {
                            *accepted = words[1] & 1 == 1;
                            *waiting = false;
                        }
                    }
                    Some(Event::SelectionRequest(r)) => {
                        self.serve(&r)?;
                    }
                    Some(Event::SelectionClear(c)) if c.selection == self.atoms.XdndSelection => {
                        // Another drag took over: this one is over.
                        if let Some(t) = over {
                            self.send(t, self.atoms.XdndLeave, [0; 4])?;
                        }
                        return Ok(Some(Outcome::Cancelled));
                    }
                    Some(_) => {}
                }
            }
        }

        /// Answer a `ConvertSelection`. `true` when data was written.
        fn serve(&self, r: &SelectionRequestEvent) -> Result<bool, OsError> {
            // An obsolete client leaves the property out: use the target.
            let property = if r.property == NONE {
                r.target
            } else {
                r.property
            };
            let mut written = false;
            if r.selection == self.atoms.XdndSelection && r.owner == self.window {
                if r.target == self.atoms.TARGETS {
                    let mut list = vec![self.atoms.TARGETS];
                    list.extend(self.offers.iter().map(|(a, _)| *a));
                    self.link
                        .change_property32(
                            PropMode::REPLACE,
                            r.requestor,
                            property,
                            self.atoms.ATOM,
                            &list,
                        )
                        .map_err(|e| failed("answering", e))?;
                    written = true;
                } else if let Some((atom, bytes)) =
                    self.offers.iter().find(|(a, _)| *a == r.target)
                    // INCR, for data larger than one request, is not
                    // spoken: such a request is refused rather than cut.
                    && bytes.len() + 64 < self.largest
                {
                    self.link
                        .change_property8(PropMode::REPLACE, r.requestor, property, *atom, bytes)
                        .map_err(|e| failed("answering", e))?;
                    written = true;
                }
            }
            let notify = SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: r.time,
                requestor: r.requestor,
                selection: r.selection,
                target: r.target,
                property: if written { property } else { NONE },
            };
            self.link
                .send_event(false, r.requestor, EventMask::NO_EVENT, notify)
                .map_err(|e| failed("answering", e))?;
            self.link.flush().map_err(|e| failed("flush", e))?;
            Ok(written && r.target != self.atoms.TARGETS)
        }

        /// A message to the target, naming it and this source; the
        /// four words after them are the message's own.
        fn send(&self, target: Target, kind: Atom, words: [u32; 4]) -> Result<(), OsError> {
            let message = ClientMessageEvent::new(
                32,
                target.window,
                kind,
                [self.window, words[0], words[1], words[2], words[3]],
            );
            self.link
                .send_event(false, target.send_to, EventMask::NO_EVENT, message)
                .map_err(|e| failed("a message to the drop target", e))?;
            self.link.flush().map_err(|e| failed("flush", e))?;
            Ok(())
        }

        fn escape_held(&self) -> Result<bool, OsError> {
            let Some(code) = self.escape else {
                return Ok(false);
            };
            let keys = self
                .link
                .query_keymap()
                .map_err(|e| failed("the keyboard", e))?
                .reply()
                .map_err(|e| failed("the keyboard", e))?
                .keys;
            Ok(keys[usize::from(code / 8)] & (1 << (code % 8)) != 0)
        }

        /// The deepest window under `(x, y)` that says `XdndAware`, or
        /// the root's (a desktop takes drops through it).
        fn target_at(&self, x: i16, y: i16) -> Result<Option<Target>, OsError> {
            let mut window = self.root;
            loop {
                let child = self
                    .link
                    .translate_coordinates(self.root, window, x, y)
                    .map_err(|e| failed("the window under the pointer", e))?
                    .reply()
                    .map_err(|e| failed("the window under the pointer", e))?
                    .child;
                if child == NONE {
                    break;
                }
                if let Some(target) = self.aware(child)? {
                    return Ok(Some(target));
                }
                window = child;
            }
            self.aware(self.root)
        }

        /// `window` as a target, if it (or its proxy) says `XdndAware`.
        fn aware(&self, window: Window) -> Result<Option<Target>, OsError> {
            let proxy = self.word(window, self.atoms.XdndProxy, AtomEnum::WINDOW.into())?;
            // A proxy is honoured only if it names itself as one (the spec's guard
            // against a stale property).
            let send_to = match proxy {
                Some(p)
                    if self.word(p, self.atoms.XdndProxy, AtomEnum::WINDOW.into())? == Some(p) =>
                {
                    p
                }
                _ => window,
            };
            let version = self.word(send_to, self.atoms.XdndAware, AtomEnum::ATOM.into())?;
            Ok(version.and_then(common_version).map(|version| Target {
                window,
                send_to,
                version,
            }))
        }

        /// The first 32-bit word of a property, if it is there. A window
        /// that has gone in between reads as having none.
        fn word(&self, window: Window, property: Atom, kind: Atom) -> Result<Option<u32>, OsError> {
            let Ok(cookie) = self.link.get_property(false, window, property, kind, 0, 1) else {
                return Err(failed("a property", "the connection is closed"));
            };
            Ok(cookie
                .reply()
                .ok()
                .and_then(|r| r.value32().and_then(|mut v| v.next())))
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod real {
    use crate::drag::{Drag, Dragging};
    use crate::error::OsError;

    pub fn start(_drag: &Drag) -> Result<Dragging, OsError> {
        Err(OsError::Unsupported("XDND outside Linux"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_the_lower_of_both_and_old_targets_are_skipped() {
        assert_eq!(common_version(5), Some(5));
        assert_eq!(common_version(4), Some(4));
        assert_eq!(common_version(9), Some(5));
        assert_eq!(common_version(2), None);
    }

    #[test]
    fn enter_and_position_words_are_packed_as_the_spec_says() {
        assert_eq!(enter_flags(5, 3), 0x0500_0000);
        assert_eq!(enter_flags(5, 4), 0x0500_0001);
        assert_eq!(packed(10, 20), (10 << 16) | 20);
        assert_eq!(packed(-1, 0), 0xffff_0000);
    }
}

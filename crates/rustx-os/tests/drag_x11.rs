//! Dragging out of the window, under X11: a real XDND exchange with a
//! target window this test makes and answers for itself.
//!
//! Two override-redirect windows side by side: the first holds the
//! press (as an application's window would, with XTest's button), the
//! second says `XdndAware` and answers like a file manager — status
//! "accepted", then `ConvertSelection` of `text/uri-list` at the drop,
//! then `XdndFinished`. The pointer is moved with XTest, so this test
//! moves the real pointer of the display it runs on.
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use rustx_os::drag::{self, Drag, Outcome};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux,
    EventMask, PropMode, StackMode, Window, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const MOTION: u8 = 6;
const PRESS: u8 = 4;
const RELEASE: u8 = 5;

fn x11() -> bool {
    std::env::var_os("DISPLAY").is_some()
        && !std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
}

fn atom(link: &RustConnection, name: &str) -> u32 {
    link.intern_atom(false, name.as_bytes())
        .unwrap()
        .reply()
        .unwrap()
        .atom
}

struct Desk {
    link: RustConnection,
    root: Window,
    /// Where the press happens: not a target.
    from: Window,
    /// The XDND target.
    to: Window,
    at: (i16, i16),
}

const SIDE: u16 = 160;

fn desk() -> Desk {
    let (link, screen) = x11rb::connect(None).unwrap();
    let screen = &link.setup().roots[screen];
    let root = screen.root;
    let at = (
        (screen.width_in_pixels / 2 - SIDE - 20) as i16,
        (screen.height_in_pixels / 2 - SIDE / 2) as i16,
    );
    let window = |x: i16, mask: EventMask| {
        let id = link.generate_id().unwrap();
        link.create_window(
            0,
            id,
            root,
            x,
            at.1,
            SIDE,
            SIDE,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(0x336699)
                .event_mask(mask),
        )
        .unwrap();
        id
    };
    let from = window(
        at.0,
        EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::STRUCTURE_NOTIFY,
    );
    let to = window(
        at.0 + SIDE as i16 + 40,
        EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE,
    );
    let aware = atom(&link, "XdndAware");
    link.change_property32(PropMode::REPLACE, to, aware, AtomEnum::ATOM, &[5])
        .unwrap();
    for w in [from, to] {
        link.map_window(w).unwrap();
        link.configure_window(w, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))
            .unwrap();
    }
    link.flush().unwrap();
    // Both mapped.
    let mut mapped = 0;
    let until = Instant::now() + Duration::from_secs(3);
    while mapped < 2 && Instant::now() < until {
        if let Some(Event::MapNotify(_)) = link.poll_for_event().unwrap() {
            mapped += 1;
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert_eq!(mapped, 2, "the two windows were not mapped");
    Desk {
        link,
        root,
        from,
        to,
        at,
    }
}

impl Desk {
    fn centre(&self, of: Window) -> (i16, i16) {
        let x = if of == self.from {
            self.at.0
        } else {
            self.at.0 + SIDE as i16 + 40
        };
        (x + SIDE as i16 / 2, self.at.1 + SIDE as i16 / 2)
    }

    fn pointer_to(&self, (x, y): (i16, i16)) {
        self.link
            .xtest_fake_input(MOTION, 0, 0, self.root, x, y, 0)
            .unwrap();
        self.link.flush().unwrap();
    }

    fn button(&self, kind: u8) {
        self.link
            .xtest_fake_input(kind, 1, 0, self.root, 0, 0, 0)
            .unwrap();
        self.link.flush().unwrap();
    }

    /// Slide from the first window to the second, a few pixels a step,
    /// answering the drag source on the way.
    fn slide(&self, target: &mut Target) {
        let (a, b) = (self.centre(self.from), self.centre(self.to));
        for step in 0..=20 {
            let x = a.0 + (b.0 - a.0) * step / 20;
            self.pointer_to((x, a.1));
            let until = Instant::now() + Duration::from_millis(15);
            while Instant::now() < until {
                target.answer(self);
            }
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.link.destroy_window(self.from);
        let _ = self.link.destroy_window(self.to);
        let _ = self.link.flush();
    }
}

/// The target's side of XDND, and what it saw.
#[derive(Default)]
struct Target {
    entered: bool,
    positions: usize,
    left: bool,
    received: Option<String>,
    source: u32,
}

impl Target {
    fn answer(&mut self, desk: &Desk) {
        let link = &desk.link;
        let Some(event) = link.poll_for_event().unwrap() else {
            std::thread::sleep(Duration::from_millis(1));
            return;
        };
        let name = |a: u32| {
            String::from_utf8(link.get_atom_name(a).unwrap().reply().unwrap().name).unwrap()
        };
        match event {
            Event::ClientMessage(m) if m.window == desk.to => {
                let words = m.data.as_data32();
                match name(m.type_).as_str() {
                    "XdndEnter" => {
                        self.entered = true;
                        self.source = words[0];
                        assert_eq!(words[1] >> 24, 5, "XDND version 5");
                    }
                    "XdndPosition" => {
                        self.positions += 1;
                        let status = ClientMessageEvent::new(
                            32,
                            words[0],
                            atom(link, "XdndStatus"),
                            [desk.to, 1, 0, 0, atom(link, "XdndActionCopy")],
                        );
                        link.send_event(false, words[0], EventMask::NO_EVENT, status)
                            .unwrap();
                        link.flush().unwrap();
                    }
                    "XdndLeave" => self.left = true,
                    "XdndDrop" => {
                        link.convert_selection(
                            desk.to,
                            atom(link, "XdndSelection"),
                            atom(link, "text/uri-list"),
                            atom(link, "RUSTX_TEST_DROP"),
                            words[2],
                        )
                        .unwrap();
                        link.flush().unwrap();
                    }
                    _ => {}
                }
            }
            Event::SelectionNotify(n) if n.requestor == desk.to => {
                assert_ne!(n.property, 0, "the source refused text/uri-list");
                let got = link
                    .get_property(true, desk.to, n.property, AtomEnum::ANY, 0, 1 << 16)
                    .unwrap()
                    .reply()
                    .unwrap();
                self.received = Some(String::from_utf8(got.value).unwrap());
                let finished = ClientMessageEvent::new(
                    32,
                    self.source,
                    atom(link, "XdndFinished"),
                    [desk.to, 1, atom(link, "XdndActionCopy"), 0, 0],
                );
                link.send_event(false, self.source, EventMask::NO_EVENT, finished)
                    .unwrap();
                link.flush().unwrap();
            }
            _ => {}
        }
    }
}

/// One test, the cases in a row: they share the real pointer.
#[test]
fn a_drag_leaves_the_window_and_is_read_by_another() {
    if !x11() {
        eprintln!("no X11 display: skipped");
        return;
    }
    // Without a held button there is nothing to drag with.
    let refused = drag::start(Drag::text("nothing held")).unwrap_err();
    assert!(refused.to_string().contains("button is held"), "{refused}");

    let dir = std::env::temp_dir().join(format!("rustx drag {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("été #1.txt");
    std::fs::write(&file, "dragged").unwrap();

    let desk = desk();

    // Dropped on the target: it reads the file's URI.
    desk.pointer_to(desk.centre(desk.from));
    desk.button(PRESS);
    std::thread::sleep(Duration::from_millis(50));
    let dragging = drag::start(Drag::files([&file])).expect("the drag starts");
    let mut target = Target::default();
    desk.slide(&mut target);
    assert!(target.entered, "the target never heard XdndEnter");
    assert!(target.positions > 0, "the target never heard XdndPosition");
    desk.button(RELEASE);
    let until = Instant::now() + Duration::from_secs(5);
    while target.received.is_none() && Instant::now() < until {
        target.answer(&desk);
    }
    let expected = format!(
        "file://{}/%C3%A9t%C3%A9%20%231.txt\r\n",
        dir.to_str().unwrap().replace(' ', "%20")
    );
    assert_eq!(target.received.as_deref(), Some(expected.as_str()));
    assert_eq!(dragging.wait(), Ok(Outcome::Dropped));

    // Released over the first window again: nothing took it.
    desk.pointer_to(desk.centre(desk.from));
    desk.button(PRESS);
    std::thread::sleep(Duration::from_millis(50));
    let dragging = drag::start(Drag::url("https://example.com/")).expect("the drag starts");
    let mut target = Target::default();
    desk.slide(&mut target);
    assert!(target.entered);
    desk.pointer_to(desk.centre(desk.from));
    let until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < until {
        target.answer(&desk);
    }
    desk.button(RELEASE);
    assert_eq!(dragging.wait(), Ok(Outcome::Cancelled));
    assert!(target.left, "the target was not told the drag left it");
    assert!(target.received.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

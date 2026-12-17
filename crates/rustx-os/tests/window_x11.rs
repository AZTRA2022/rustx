//! La fenêtre, sous X11 : une vraie fenêtre, un vrai gestionnaire de
//! fenêtres. Sauté sans serveur X, ou sans gestionnaire (Xvfb nu) : tout
//! ce qui suit est une demande que seul un gestionnaire honore.
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use rustx_os::window::{self, Dressing, Pane, Spread};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

fn atom(link: &impl Connection, name: &str) -> u32 {
    link.intern_atom(false, name.as_bytes())
        .unwrap()
        .reply()
        .unwrap()
        .atom
}

fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "never happened: {what}"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn a_window_is_spread_raised_undressed_and_closed_by_the_window_manager() {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("no X11 display: skipped");
        return;
    }
    let (link, screen) = x11rb::connect(None).unwrap();
    let root = link.setup().roots[screen].root;
    let check = atom(&link, "_NET_SUPPORTING_WM_CHECK");
    let wm = link
        .get_property(false, root, check, AtomEnum::WINDOW, 0, 1)
        .unwrap()
        .reply()
        .unwrap();
    if wm.value32().and_then(|mut v| v.next()).is_none() {
        eprintln!("no window manager: skipped");
        return;
    }

    let window = link.generate_id().unwrap();
    link.create_window(
        0,
        window,
        root,
        40,
        40,
        320,
        200,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
    )
    .unwrap();
    let (protocols, delete) = (atom(&link, "WM_PROTOCOLS"), atom(&link, "WM_DELETE_WINDOW"));
    link.change_property32(
        PropMode::REPLACE,
        window,
        protocols,
        AtomEnum::ATOM,
        &[delete],
    )
    .unwrap();
    link.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"rustx window test",
    )
    .unwrap();
    link.map_window(window).unwrap();
    link.flush().unwrap();
    loop {
        if let Event::MapNotify(_) = link.wait_for_event().unwrap() {
            break;
        }
    }
    let pane = Pane(window as isize);
    let states = || -> Vec<u32> {
        let state = atom(&link, "_NET_WM_STATE");
        let reply = link
            .get_property(false, window, state, AtomEnum::ATOM, 0, 32)
            .unwrap()
            .reply()
            .unwrap();
        reply.value32().map(|v| v.collect()).unwrap_or_default()
    };

    assert_eq!(window::spread_of(pane).unwrap(), Spread::Normal);
    window::spread(pane, Spread::Maximized).unwrap();
    eventually("maximized", || {
        window::spread_of(pane).unwrap() == Spread::Maximized
    });
    window::spread(pane, Spread::Normal).unwrap();
    eventually("back to normal", || {
        window::spread_of(pane).unwrap() == Spread::Normal
    });

    let above = atom(&link, "_NET_WM_STATE_ABOVE");
    window::on_top(pane, true).unwrap();
    eventually("above", || states().contains(&above));
    window::on_top(pane, false).unwrap();
    eventually("not above", || !states().contains(&above));

    window::dress(pane, Dressing::None).unwrap();
    let motif = atom(&link, "_MOTIF_WM_HINTS");
    let hints = link
        .get_property(false, window, motif, motif, 0, 5)
        .unwrap()
        .reply()
        .unwrap();
    let hints: Vec<u32> = hints.value32().unwrap().collect();
    assert_eq!(hints[2], 0, "no decorations asked for");

    window::close(pane).unwrap();
    let start = Instant::now();
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "WM_DELETE_WINDOW never arrived"
        );
        match link.poll_for_event().unwrap() {
            Some(Event::ClientMessage(m)) if m.type_ == protocols => {
                assert_eq!(m.data.as_data32()[0], delete);
                break;
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    link.destroy_window(window).unwrap();
    link.flush().unwrap();
}

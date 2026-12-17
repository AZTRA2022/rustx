//! Un raccourci global entend une touche pressée hors de l'application.
//! Sous X11 seulement (Xvfb en CI) : la touche est simulée par XTest, et
//! la combinaison est assez rare pour n'être tenue par personne.
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::protocol::xtest::ConnectionExt as _;

const KEYS: &str = "Ctrl+Alt+Shift+Super+F12";

fn code(link: &impl Connection, sym: u32) -> u8 {
    let setup = link.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let map = link
        .get_keyboard_mapping(first, last - first + 1)
        .unwrap()
        .reply()
        .unwrap();
    let per = usize::from(map.keysyms_per_keycode);
    first
        + map
            .keysyms
            .chunks(per)
            .position(|s| s.contains(&sym))
            .expect("a keycode") as u8
}

#[test]
fn a_global_shortcut_hears_a_key_pressed_anywhere() {
    if std::env::var_os("DISPLAY").is_none()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
    {
        eprintln!("no X11 display: skipped");
        return;
    }
    let shortcut = rustx_os::shortcut::Shortcut::listen(KEYS).expect("the combination is free");
    assert_eq!(shortcut.pressed(), 0);

    let (link, screen) = x11rb::connect(None).unwrap();
    let root = link.setup().roots[screen].root;
    // Control_L, Alt_L, Shift_L, Super_L, F12.
    let keys: Vec<u8> = [0xFFE3, 0xFFE9, 0xFFE1, 0xFFEB, 0xFFC9]
        .into_iter()
        .map(|s| code(&link, s))
        .collect();
    for _ in 0..2 {
        for k in &keys {
            link.xtest_fake_input(2, *k, 0, root, 0, 0, 0).unwrap(); // KeyPress
        }
        for k in keys.iter().rev() {
            link.xtest_fake_input(3, *k, 0, root, 0, 0, 0).unwrap(); // KeyRelease
        }
    }
    link.flush().unwrap();

    let started = Instant::now();
    let mut seen = 0;
    while seen < 2 && started.elapsed() < Duration::from_secs(3) {
        seen += shortcut.pressed();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(seen, 2, "two presses, two counted");

    // Held: a second listener is told it is taken.
    match rustx_os::shortcut::Shortcut::listen(KEYS) {
        Err(rustx_os::OsError::Busy(_)) => {}
        other => panic!("expected Busy, got {other:?}"),
    }
    // Dropped: free again.
    drop(shortcut);
    drop(rustx_os::shortcut::Shortcut::listen(KEYS).expect("free once dropped"));
}

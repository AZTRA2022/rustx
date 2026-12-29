//! L'icône de barre système sous Linux, vue par une barre : un bus de
//! session privé, un faux `StatusNotifierWatcher` qui reçoit l'icône, et
//! ce test qui joue l'hôte (clic, menu, choix d'une ligne).
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustx_os::tray::{Icon, Item};
use zbus::blocking::connection;
use zbus::interface;
use zbus::zvariant::OwnedValue;

/// Une ligne de menu dbusmenu : son id, ses propriétés, ses enfants.
type Node = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

struct Watcher {
    items: Arc<Mutex<Vec<String>>>,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: String) {
        self.items.lock().unwrap().push(service);
    }
    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
}

fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_bar_shows_the_icon_and_reads_its_menu() {
    let Ok(mut daemon) = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
    else {
        eprintln!("no dbus-daemon: skipped");
        return;
    };
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    // Seul test de ce binaire : personne d'autre ne lit l'environnement.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", address.trim()) };

    let items = Arc::new(Mutex::new(Vec::new()));
    let watcher = connection::Builder::session()
        .unwrap()
        .name("org.kde.StatusNotifierWatcher")
        .unwrap()
        .serve_at(
            "/StatusNotifierWatcher",
            Watcher {
                items: Arc::clone(&items),
            },
        )
        .unwrap()
        .build()
        .unwrap();

    let icon_file = std::env::temp_dir().join(format!("rustx-tray-{}.ico", std::process::id()));
    std::fs::write(&icon_file, ico()).unwrap();
    let icon = Icon::new(&icon_file, "Mon logiciel").expect("the bar accepts it");
    assert_eq!(rustx_os::tray::shown(), 1);
    icon.menu(&[
        Item::new("open", "Ouvrir"),
        Item::separator(),
        Item::new("quit", "Quitter"),
    ])
    .unwrap();

    let service = wait_for(|| items.lock().unwrap().first().cloned());
    let host = connection::Builder::session().unwrap().build().unwrap();
    let item = zbus::blocking::Proxy::new(
        &host,
        service.as_str(),
        "/StatusNotifierItem",
        "org.kde.StatusNotifierItem",
    )
    .unwrap();
    assert_eq!(
        item.get_property::<String>("Title").unwrap(),
        "Mon logiciel"
    );
    let pixmaps: Vec<(i32, i32, Vec<u8>)> = item.get_property("IconPixmap").unwrap();
    assert_eq!(pixmaps[0].0, 2);
    let menu_path: zbus::zvariant::OwnedObjectPath = item.get_property("Menu").unwrap();

    item.call_method("Activate", &(0i32, 0i32)).unwrap();
    assert_eq!(wait_for(|| icon.clicked()), rustx_os::tray::CLICK);

    let menu = zbus::blocking::Proxy::new(
        &host,
        service.as_str(),
        menu_path.as_str(),
        "com.canonical.dbusmenu",
    )
    .unwrap();
    let (revision, (root, _, children)): (u32, Node) = menu
        .call("GetLayout", &(0i32, -1i32, Vec::<String>::new()))
        .unwrap();
    assert!(revision >= 2, "the menu was set after the icon");
    assert_eq!((root, children.len()), (0, 3));
    let props: Vec<(i32, HashMap<String, OwnedValue>)> = menu
        .call("GetGroupProperties", &(vec![3i32], Vec::<String>::new()))
        .unwrap();
    assert_eq!(
        String::try_from(props[0].1["label"].clone()).unwrap(),
        "Quitter"
    );

    menu.call_method(
        "Event",
        &(3i32, "clicked", zbus::zvariant::Value::from(0i32), 0u32),
    )
    .unwrap();
    assert_eq!(wait_for(|| icon.clicked()), "quit");

    // The panel restarts: its watcher leaves the bus and a new one, with
    // an empty list, takes the name. The icon registers again by itself.
    drop(watcher);
    std::thread::sleep(Duration::from_millis(200));
    let again = Arc::new(Mutex::new(Vec::new()));
    let _restarted = connection::Builder::session()
        .unwrap()
        .name("org.kde.StatusNotifierWatcher")
        .unwrap()
        .serve_at(
            "/StatusNotifierWatcher",
            Watcher {
                items: Arc::clone(&again),
            },
        )
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(wait_for(|| again.lock().unwrap().first().cloned()), service);

    drop(icon);
    assert_eq!(rustx_os::tray::shown(), 0);
    let _ = std::fs::remove_file(&icon_file);
    let _ = daemon.kill();
}

/// Un `.ico` d'une image BMP 32 bits de 2×1.
fn ico() -> Vec<u8> {
    let mut dib = Vec::new();
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&2i32.to_le_bytes());
    dib.extend_from_slice(&2i32.to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&[0; 24]);
    dib.extend_from_slice(&[0, 0, 255, 255, 255, 0, 0, 255]);
    dib.extend_from_slice(&[0; 4]);
    let mut ico = vec![0, 0, 1, 0, 1, 0];
    ico.extend_from_slice(&[2, 1, 0, 0, 1, 0, 32, 0]);
    ico.extend_from_slice(&(dib.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&dib);
    ico
}

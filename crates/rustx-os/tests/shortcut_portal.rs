//! Les raccourcis globaux sous Wayland, vus par un portail : un bus de
//! session privé et un faux `xdg-desktop-portal` qui sert
//! `GlobalShortcuts` comme le fait celui de KDE — chaque appel répond par
//! un signal `Response` sur le chemin de sa requête.
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use zbus::blocking::connection;
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, interface};

type Options = HashMap<String, OwnedValue>;

#[derive(Default)]
struct Seen {
    triggers: Vec<String>,
    closed: usize,
}

struct Portal {
    seen: Arc<Mutex<Seen>>,
}

fn owned(v: Value<'_>) -> OwnedValue {
    v.try_to_owned().unwrap()
}

async fn respond(
    conn: &Connection,
    header: &Header<'_>,
    token: &str,
    results: Options,
) -> OwnedObjectPath {
    let sender = header.sender().unwrap().as_str().to_string();
    let path = format!(
        "/org/freedesktop/portal/desktop/request/{}/{token}",
        sender.trim_start_matches(':').replace('.', "_")
    );
    conn.emit_signal(
        Some(sender.as_str()),
        path.as_str(),
        "org.freedesktop.portal.Request",
        "Response",
        &(0u32, results),
    )
    .await
    .unwrap();
    OwnedObjectPath::try_from(path).unwrap()
}

fn text(options: &Options, key: &str) -> String {
    String::try_from(options[key].clone()).unwrap()
}

struct Session {
    seen: Arc<Mutex<Seen>>,
}

#[interface(name = "org.freedesktop.portal.Session")]
impl Session {
    fn close(&self) {
        self.seen.lock().unwrap().closed += 1;
    }
}

#[interface(name = "org.freedesktop.portal.GlobalShortcuts")]
impl Portal {
    async fn create_session(
        &self,
        options: Options,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> OwnedObjectPath {
        let session = format!(
            "/org/freedesktop/portal/desktop/session/x/{}",
            text(&options, "session_handle_token")
        );
        conn.object_server()
            .at(
                session.as_str(),
                Session {
                    seen: Arc::clone(&self.seen),
                },
            )
            .await
            .unwrap();
        let mut results = Options::new();
        results.insert(
            "session_handle".into(),
            owned(Value::from(session.as_str())),
        );
        respond(conn, &header, &text(&options, "handle_token"), results).await
    }

    async fn bind_shortcuts(
        &self,
        _session: OwnedObjectPath,
        shortcuts: Vec<(String, Options)>,
        _parent: String,
        options: Options,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> OwnedObjectPath {
        // F9 est tenu par « une autre application » : le bureau ne le rend pas.
        let kept: Vec<(String, Options)> = shortcuts
            .into_iter()
            .filter(|(id, _)| !id.contains("F9"))
            .collect();
        for (_, props) in &kept {
            self.seen
                .lock()
                .unwrap()
                .triggers
                .push(text(props, "preferred_trigger"));
        }
        let mut results = Options::new();
        results.insert("shortcuts".into(), owned(Value::from(kept)));
        respond(conn, &header, &text(&options, "handle_token"), results).await
    }
}

fn wait_for(mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(5), "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_wayland_shortcut_goes_through_the_portal() {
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
    unsafe {
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", address.trim());
        std::env::set_var("XDG_SESSION_TYPE", "wayland");
    }

    let seen = Arc::new(Mutex::new(Seen::default()));
    let portal = connection::Builder::session()
        .unwrap()
        .name("org.freedesktop.portal.Desktop")
        .unwrap()
        .serve_at(
            "/org/freedesktop/portal/desktop",
            Portal {
                seen: Arc::clone(&seen),
            },
        )
        .unwrap()
        .build()
        .unwrap();

    let shortcut =
        rustx_os::shortcut::Shortcut::listen("Ctrl+Shift+R").expect("bound by the portal");
    assert_eq!(seen.lock().unwrap().triggers, ["CTRL+SHIFT+r"]);
    assert_eq!(shortcut.pressed(), 0);

    let session = "/org/freedesktop/portal/desktop/session/x/".to_string();
    let press = |id: &str| {
        // La session que le portail a créée : la seule servie sous ce préfixe.
        let sessions: Vec<String> = {
            let introspect: String = zbus::blocking::Proxy::new(
                &portal,
                "org.freedesktop.portal.Desktop",
                session.trim_end_matches('/'),
                "org.freedesktop.DBus.Introspectable",
            )
            .unwrap()
            .call("Introspect", &())
            .unwrap();
            introspect
                .split("<node name=\"")
                .skip(1)
                .map(|n| format!("{session}{}", &n[..n.find('"').unwrap()]))
                .collect()
        };
        for s in sessions {
            portal
                .emit_signal(
                    None::<&str>,
                    "/org/freedesktop/portal/desktop",
                    "org.freedesktop.portal.GlobalShortcuts",
                    "Activated",
                    &(
                        OwnedObjectPath::try_from(s).unwrap(),
                        id,
                        0u64,
                        Options::new(),
                    ),
                )
                .unwrap();
        }
    };
    press("Ctrl+Shift+R");
    press("Ctrl+Shift+R");
    press("someone else's");
    let mut total = 0;
    wait_for(|| {
        total += shortcut.pressed();
        total >= 2
    });
    std::thread::sleep(Duration::from_millis(100));
    total += shortcut.pressed();
    assert_eq!(total, 2, "two presses of ours, none of another id");

    match rustx_os::shortcut::Shortcut::listen("Ctrl+F9") {
        Err(rustx_os::OsError::Busy(_)) => {}
        other => panic!("expected Busy, got {:?}", other.map(|_| ())),
    }
    assert_eq!(
        seen.lock().unwrap().closed,
        1,
        "the refused session is closed"
    );

    drop(shortcut);
    assert_eq!(
        seen.lock().unwrap().closed,
        2,
        "dropping it closes its session"
    );
    let _ = daemon.kill();
}

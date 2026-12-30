//! The badge and the progress bar on the application's launcher icon:
//! `com.canonical.Unity.LauncherEntry`.
//!
//! The one convention Linux docks read for both. The application keeps an
//! object on the session bus and sends `Update(app_uri, properties)` each
//! time something changes; a dock that starts later asks the object with
//! `Query()`. Ubuntu's dock (Dash to Dock), KDE Plasma's task manager,
//! Plank and Latte draw it; stock GNOME Shell without that extension does
//! not, and says nothing.
//!
//! The dock matches `app_uri` (`application://name.desktop`) with the
//! launcher it shows, so a program with no desktop entry of its own (run
//! from a build folder) has no icon to draw on, and the call refuses.
//! The entry is found as `tasks::offer` finds it.
//!
//! The quicklist (a dbusmenu of actions on the same object) is not
//! published: the `[Desktop Action]` groups `tasks::offer` writes already
//! fill that menu, and docks that read both would list every action twice.

use std::collections::HashMap;
use std::sync::Mutex;

use zbus::blocking::Connection;
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

use crate::error::OsError;

type Props = HashMap<String, OwnedValue>;

/// What the icon shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shown {
    pub count: Option<u32>,
    pub progress: Option<f64>,
}

impl Shown {
    /// The properties of `Update` and `Query`: every key, so that a dock
    /// that missed an update still ends up right.
    fn props(&self) -> Props {
        let owned = |v: Value<'_>| v.try_to_owned().expect("no file descriptor");
        let mut p = Props::new();
        p.insert(
            "count".into(),
            owned(Value::from(i64::from(self.count.unwrap_or(0)))),
        );
        p.insert(
            "count-visible".into(),
            owned(Value::from(self.count.is_some())),
        );
        p.insert(
            "progress".into(),
            owned(Value::from(self.progress.unwrap_or(0.0))),
        );
        p.insert(
            "progress-visible".into(),
            owned(Value::from(self.progress.is_some())),
        );
        p
    }
}

struct Entry {
    app_uri: String,
    shown: Shown,
}

#[interface(name = "com.canonical.Unity.LauncherEntry")]
impl Entry {
    fn query(&self) -> (String, Props) {
        (self.app_uri.clone(), self.shown.props())
    }

    #[zbus(signal)]
    async fn update(
        emitter: &SignalEmitter<'_>,
        app_uri: &str,
        properties: Props,
    ) -> zbus::Result<()>;
}

/// Where the object lives: any path works, docks listen to the signal by
/// interface. One per process.
fn path() -> String {
    format!("/com/canonical/unity/launcherentry/{}", std::process::id())
}

fn bus(what: impl std::fmt::Display) -> OsError {
    OsError::Platform(format!("D-Bus (launcher entry): {what}"))
}

/// The object and what it shows, for this process.
pub(crate) struct Launcher {
    link: Connection,
    path: String,
}

impl Launcher {
    /// Serve the entry for `app_uri` on `link`.
    pub(crate) fn on(link: Connection, app_uri: String) -> Result<Self, OsError> {
        let path = path();
        link.object_server()
            .at(
                path.as_str(),
                Entry {
                    app_uri,
                    shown: Shown::default(),
                },
            )
            .map_err(bus)?;
        Ok(Self { link, path })
    }

    /// Change what the icon shows, and tell the docks.
    pub(crate) fn show(&self, change: impl FnOnce(&mut Shown)) -> Result<(), OsError> {
        let entry = self
            .link
            .object_server()
            .interface::<_, Entry>(self.path.as_str())
            .map_err(bus)?;
        let (uri, props) = {
            let mut held = entry.get_mut();
            change(&mut held.shown);
            (held.app_uri.clone(), held.shown.props())
        };
        zbus::block_on(Entry::update(entry.signal_emitter(), &uri, props)).map_err(bus)
    }
}

static LAUNCHER: Mutex<Option<Launcher>> = Mutex::new(None);

/// `application://name.desktop` for this program's installed entry.
fn app_uri() -> Result<String, OsError> {
    let applications = super::tasks::applications()?;
    let program = crate::tasks::own_program()?;
    let file = super::tasks::find(&applications, &program).ok_or_else(|| {
        OsError::Platform(format!(
            "no desktop entry in {} starts {}: a dock draws the badge and the progress on the \
             installed application's launcher (`rustx::os::install`), and this copy is not \
             installed for this user",
            applications.display(),
            program.display()
        ))
    })?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(format!("application://{name}"))
}

/// Change what this process's launcher icon shows.
pub(crate) fn show(change: impl FnOnce(&mut Shown)) -> Result<(), OsError> {
    crate::refuse_when_headless("show a badge or progress on the launcher icon")?;
    let mut held = LAUNCHER.lock().unwrap_or_else(|p| p.into_inner());
    if held.is_none() {
        let uri = app_uri()?;
        let link = Connection::session().map_err(bus)?;
        *held = Some(Launcher::on(link, uri)?);
    }
    held.as_ref().expect("set above").show(change)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;

    /// A private session bus, so the test neither needs nor disturbs the
    /// desktop's. Skipped where `dbus-daemon` is missing.
    fn private_bus() -> Option<(std::process::Child, String)> {
        let mut child = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.as_mut()?)
            .read_line(&mut line)
            .ok()?;
        Some((child, line.trim().to_string()))
    }

    #[test]
    fn a_badge_and_progress_reach_a_dock_listening_on_the_bus() {
        let Some((mut daemon, address)) = private_bus() else {
            eprintln!("no dbus-daemon: skipped");
            return;
        };
        let connect = || {
            zbus::blocking::connection::Builder::address(address.as_str())
                .unwrap()
                .build()
                .unwrap()
        };
        let dock = connect();
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("com.canonical.Unity.LauncherEntry")
            .unwrap()
            .member("Update")
            .unwrap()
            .build();
        let mut updates =
            zbus::blocking::MessageIterator::for_match_rule(rule, &dock, None).unwrap();

        let launcher = Launcher::on(connect(), "application://notes.desktop".into()).unwrap();
        launcher
            .show(|s| {
                s.count = Some(3);
                s.progress = Some(0.25);
            })
            .unwrap();

        let message = updates.next().unwrap().unwrap();
        let (uri, props): (String, HashMap<String, OwnedValue>) =
            message.body().deserialize().unwrap();
        assert_eq!(uri, "application://notes.desktop");
        assert_eq!(i64::try_from(&props["count"]).unwrap(), 3);
        assert!(bool::try_from(&props["count-visible"]).unwrap());
        assert_eq!(f64::try_from(&props["progress"]).unwrap(), 0.25);

        // A dock that starts now asks.
        let reply = dock
            .call_method(
                launcher.link.unique_name().map(|n| n.as_str()),
                path().as_str(),
                Some("com.canonical.Unity.LauncherEntry"),
                "Query",
                &(),
            )
            .unwrap();
        let (uri, props): (String, HashMap<String, OwnedValue>) =
            reply.body().deserialize().unwrap();
        assert_eq!(uri, "application://notes.desktop");
        assert!(bool::try_from(&props["progress-visible"]).unwrap());

        launcher.show(|s| s.count = None).unwrap();
        let message = updates.next().unwrap().unwrap();
        let (_, props): (String, HashMap<String, OwnedValue>) =
            message.body().deserialize().unwrap();
        assert!(!bool::try_from(&props["count-visible"]).unwrap());

        let _ = daemon.kill();
        let _ = daemon.wait();
    }
}

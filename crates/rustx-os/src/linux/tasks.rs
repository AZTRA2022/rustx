//! The menu on the application's icon, under Linux: `[Desktop Action …]`
//! groups in the application's own `.desktop` file.
//!
//! GNOME Shell, KDE Plasma, Cinnamon, Budgie and the Ubuntu dock read
//! them and show them on a right click of the launcher. They are static:
//! the desktop reads the file, not the running program.
//!
//! The file rewritten is the per-user one `install.rs` (or `rustx
//! package`'s `install.sh`) writes, found under
//! `$XDG_DATA_HOME/applications` (or `~/.local/share/applications`) by the
//! program its `Exec=` names: this running binary. A program run from a
//! build folder, or installed by a system package under `/usr`, has no
//! such file of its own, and [`offer`] refuses in a sentence rather than
//! write one the user never installed.
//!
//! The dynamic way (a dbusmenu quicklist on `com.canonical.Unity.LauncherEntry`)
//! is not published: docks that read both would list each action twice. The
//! same object carries the badge and the progress (`launcher.rs`).

use std::path::{Path, PathBuf};

use crate::desktop_entry::{runs, with_actions};
use crate::error::OsError;
use crate::tasks::{Task, own_program};

pub const AVAILABLE: bool = true;

/// The per-user `.desktop` file in `applications` that starts `program`.
pub(crate) fn find(applications: &Path, program: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(applications)
        .ok()?
        .flatten()
        .map(|each| each.path())
        .filter(|path| path.extension().is_some_and(|e| e == "desktop"))
        .filter(|path| {
            std::fs::read_to_string(path).is_ok_and(|text| {
                runs(&text, program) && !text.lines().any(|line| line == "NoDisplay=true")
            })
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Rewrite the entry in `applications` that starts `program`.
pub(crate) fn offer_in(applications: &Path, program: &Path, tasks: &[Task]) -> Result<(), OsError> {
    let Some(file) = find(applications, program) else {
        return Err(OsError::Platform(format!(
            "no desktop entry in {} starts {}: the menu on the icon is written into the \
             installed application's own entry (`rustx::os::install`), and this copy is not \
             installed for this user",
            applications.display(),
            program.display()
        )));
    };
    let text = std::fs::read_to_string(&file)
        .map_err(|error| OsError::File(format!("{}: {error}", file.display())))?;
    let rewritten = with_actions(&text, tasks);
    if rewritten != text {
        std::fs::write(&file, rewritten)
            .map_err(|error| OsError::File(format!("{}: {error}", file.display())))?;
    }
    Ok(())
}

pub(crate) fn applications() -> Result<PathBuf, OsError> {
    Ok(crate::install::data_home()?.join("applications"))
}

pub fn offer(tasks: &[Task]) -> Result<(), OsError> {
    crate::refuse_when_headless("rewrite this application's desktop entry")?;
    offer_in(&applications()?, &own_program()?, tasks)
}

/// No `AppUserModelID` outside Windows: nothing to declare.
pub fn app_id(_: &str) -> Result<(), OsError> {
    Ok(())
}

pub fn clear() -> Result<(), OsError> {
    crate::refuse_when_headless("rewrite this application's desktop entry")?;
    match offer_in(&applications()?, &own_program()?, &[]) {
        // Nothing installed: there was no menu to clear.
        Err(OsError::Platform(_)) => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustx-tasks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        dir
    }

    fn task(label: &str, argument: &str) -> Task {
        Task {
            label: label.into(),
            tooltip: String::new(),
            program: "/opt/my app/app".into(),
            arguments: vec![argument.into()],
        }
    }

    #[test]
    fn the_installed_entry_gains_the_actions_and_loses_them_again() {
        let dir = folder("offer");
        let program = Path::new("/opt/my app/app");
        let entry = crate::desktop_entry::Entry {
            name: "My App",
            exec: crate::desktop_entry::exec(program, &[], None),
            keys: vec![("Terminal", "false".into())],
            actions: &[],
        }
        .text();
        std::fs::write(dir.join("my-app.desktop"), &entry).expect("written");
        // A handler entry for the same program is not the one rewritten.
        std::fs::write(
            dir.join("a-handler.desktop"),
            "[Desktop Entry]\nExec=\"/opt/my app/app\" %u\nNoDisplay=true\n",
        )
        .expect("written");
        offer_in(&dir, program, &[task("New", "--new")]).expect("offered");
        let text = std::fs::read_to_string(dir.join("my-app.desktop")).expect("read");
        assert!(text.contains("Actions=new;\n"), "{text}");
        assert!(text.contains("Exec=\"/opt/my app/app\" --new\n"), "{text}");
        offer_in(&dir, program, &[]).expect("cleared");
        let text = std::fs::read_to_string(dir.join("my-app.desktop")).expect("read");
        assert_eq!(text, entry);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_that_is_not_installed_is_refused_in_a_sentence() {
        let dir = folder("none");
        let said = offer_in(&dir, Path::new("/elsewhere/app"), &[task("New", "--new")])
            .expect_err("refused");
        assert!(said.to_string().contains("not installed"), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

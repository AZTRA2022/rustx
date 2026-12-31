//! The one writer of freedesktop `.desktop` files: the installed
//! application's entry (`install.rs`), its autostart copy
//! (`linux/autostart.rs`), the file and URL handlers (`linux/shell.rs`),
//! the `[Desktop Action …]` groups of the icon's menu (`linux/tasks.rs`),
//! and the entries `rustx package` and `rustx build` write (`rustx-cli`).
//!
//! Written once so that `Exec=` is quoted the same way everywhere: a
//! path with a space, a `%` or a `$` in it is one argument in every
//! entry, by the rules of the Desktop Entry Specification (1.5, "The
//! Exec key"), and not in some.
//!
//! Plain text, compiled on every platform and tested on every machine.

use std::path::Path;

use crate::tasks::Task;

/// A string value: one line, `\` doubled, as the specification's
/// general escape rule asks.
fn value(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(['\n', '\r'], " ")
        .replace('\t', "\\t")
}

/// One argument of `Exec=`, quoted when it needs to be.
///
/// The order is the specification's: the quoting rule first (`"`, `` ` ``,
/// `$` and `\` escaped inside double quotes), then `%` doubled so that it
/// is not a field code, and the general string escape applied to the whole
/// line by [`exec`].
fn argument(text: &str, always: bool) -> String {
    const RESERVED: &[char] = &[
        ' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(',
        ')', '`',
    ];
    let quoted = if always || text.is_empty() || text.contains(RESERVED) {
        let mut out = String::from("\"");
        for letter in text.chars() {
            if matches!(letter, '"' | '`' | '$' | '\\') {
                out.push('\\');
            }
            out.push(letter);
        }
        out.push('"');
        out
    } else {
        text.to_string()
    };
    quoted.replace('%', "%%")
}

/// The value of `Exec=`: the program, always quoted, its arguments, and
/// the field code (`%f`, `%u`, `%U`) when there is one.
pub fn exec(program: &Path, arguments: &[String], field: Option<&str>) -> String {
    let mut line = argument(&program.display().to_string(), true);
    for each in arguments {
        line.push(' ');
        line.push_str(&argument(each, false));
    }
    if let Some(field) = field {
        line.push(' ');
        line.push_str(field);
    }
    // The general escape rule last: a `\` the quoting added becomes `\\`.
    line.replace('\\', "\\\\")
}

/// A `[Desktop Entry]` group.
#[derive(Debug, Clone, Default)]
pub struct Entry<'a> {
    pub name: &'a str,
    /// Already made by [`exec`].
    pub exec: String,
    /// Any other keys, in order, values as they are to be written (they
    /// are escaped as the Desktop Entry rules ask).
    pub keys: Vec<(&'a str, String)>,
    /// The `[Desktop Action …]` groups: the menu on the application's icon.
    pub actions: &'a [Task],
}

impl Entry<'_> {
    pub fn text(&self) -> String {
        let mut out = String::from("[Desktop Entry]\nType=Application\n");
        out.push_str(&format!("Name={}\n", value(self.name)));
        out.push_str(&format!("Exec={}\n", self.exec));
        for (key, text) in &self.keys {
            out.push_str(&format!("{key}={}\n", value(text)));
        }
        out.push_str(&actions(self.actions));
        out
    }
}

/// An action's identifier: letters, digits and `-`, unique in the file.
fn identifiers(tasks: &[Task]) -> Vec<String> {
    let mut taken: Vec<String> = Vec::new();
    for task in tasks {
        let base = crate::install::slug(&task.label);
        let mut id = base.clone();
        let mut n = 2;
        while taken.contains(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        taken.push(id);
    }
    taken
}

/// The `Actions=` key and its groups; empty when there are none.
///
/// The `Actions=` line is written right here, after the other keys of
/// `[Desktop Entry]`: the groups follow it, so the key is still in the
/// main group.
fn actions(tasks: &[Task]) -> String {
    if tasks.is_empty() {
        return String::new();
    }
    let ids = identifiers(tasks);
    let mut out = format!("Actions={};\n", ids.join(";"));
    for (task, id) in tasks.iter().zip(&ids) {
        out.push_str(&format!(
            "\n[Desktop Action {id}]\nName={}\nExec={}\n",
            value(&task.label),
            exec(&task.program, &task.arguments, None)
        ));
    }
    out
}

/// `text` with its actions replaced by `tasks`: every `Actions=` line
/// and every `[Desktop Action …]` group goes, the rest of the file stays
/// as it was, and the new ones are added at the end of `[Desktop Entry]`.
pub(crate) fn with_actions(text: &str, tasks: &[Task]) -> String {
    let mut main = String::new();
    let mut rest = String::new();
    let mut group = "";
    for line in text.lines() {
        if line.starts_with('[') {
            group = if line.trim() == "[Desktop Entry]" {
                "main"
            } else if line.starts_with("[Desktop Action ") {
                "action"
            } else {
                "other"
            };
        }
        match group {
            "main" if !line.starts_with("Actions=") => {
                main.push_str(line);
                main.push('\n');
            }
            "other" => {
                rest.push_str(line);
                rest.push('\n');
            }
            // Before any group (comments), kept in front.
            "" => {
                main.push_str(line);
                main.push('\n');
            }
            _ => {}
        }
    }
    let main = main.trim_end().to_string() + "\n";
    let mut out = main + &actions(tasks);
    if !rest.is_empty() {
        out.push('\n');
        out.push_str(&rest);
    }
    out
}

/// Whether the file `text` starts `program` — its `Exec=` in the main group
/// names it first, quoted as [`exec`] writes it, or bare as `rustx
/// package`'s `install.sh` writes it (`Exec=/opt/app/app %U`).
pub(crate) fn runs(text: &str, program: &Path) -> bool {
    let quoted = format!("Exec={}", exec(program, &[], None));
    let bare = format!("Exec={}", argument(&program.display().to_string(), false));
    let mut main = false;
    for line in text.lines() {
        if line.starts_with('[') {
            main = line.trim() == "[Desktop Entry]";
        } else if main
            && [&quoted, &bare]
                .iter()
                .any(|want| line == want.as_str() || line.starts_with(&format!("{want} ")))
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(label: &str, arguments: &[&str]) -> Task {
        Task {
            label: label.to_string(),
            tooltip: String::new(),
            program: "/opt/My App/app".into(),
            arguments: arguments.iter().map(|a| a.to_string()).collect(),
        }
    }

    #[test]
    fn exec_quotes_the_program_and_what_needs_it_and_doubles_percent() {
        let line = exec(
            Path::new("/opt/My App/app"),
            &["--open".into(), "a b".into(), "100%".into(), "$HOME".into()],
            Some("%U"),
        );
        assert_eq!(line, r#""/opt/My App/app" --open "a b" 100%% "\\$HOME" %U"#);
    }

    #[test]
    fn a_backslash_in_a_path_is_four_in_the_file() {
        // The specification's own example: one `\` in a quoted argument
        // is written `\\\\`.
        let line = exec(Path::new(r"/tmp/a\b"), &[], None);
        assert_eq!(line, r#""/tmp/a\\\\b""#);
    }

    #[test]
    fn an_entry_with_actions_is_what_a_launcher_reads() {
        let tasks = [task("New window", &["--new"]), task("New window", &[])];
        let text = Entry {
            name: "My App",
            exec: exec(Path::new("/opt/My App/app"), &[], None),
            keys: vec![("Terminal", "false".into())],
            actions: &tasks,
        }
        .text();
        assert_eq!(
            text,
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=My App\n\
             Exec=\"/opt/My App/app\"\n\
             Terminal=false\n\
             Actions=new-window;new-window-2;\n\
             \n\
             [Desktop Action new-window]\n\
             Name=New window\n\
             Exec=\"/opt/My App/app\" --new\n\
             \n\
             [Desktop Action new-window-2]\n\
             Name=New window\n\
             Exec=\"/opt/My App/app\"\n"
        );
    }

    #[test]
    fn replacing_actions_keeps_the_rest_and_drops_the_old_ones() {
        let before = "[Desktop Entry]\nType=Application\nName=A\nExec=\"/a\"\nActions=old;\n\n\
                      [Desktop Action old]\nName=Old\nExec=\"/a\" --old\n\n\
                      [X-Other]\nKey=1\n";
        let after = with_actions(before, &[task("Fresh", &["--fresh"])]);
        assert!(!after.contains("old"), "{after}");
        assert!(after.contains("Actions=fresh;\n"), "{after}");
        assert!(
            after.contains("[Desktop Action fresh]\nName=Fresh\n"),
            "{after}"
        );
        assert!(after.contains("[X-Other]\nKey=1\n"), "{after}");
        assert!(after.starts_with("[Desktop Entry]\nType=Application\nName=A\nExec=\"/a\"\n"));
        let cleared = with_actions(&after, &[]);
        assert!(!cleared.contains("Action"), "{cleared}");
    }

    #[test]
    fn an_entry_is_found_by_the_program_it_runs() {
        let text = "[Desktop Entry]\nExec=\"/opt/My App/app\" %U\n";
        assert!(runs(text, Path::new("/opt/My App/app")));
        assert!(!runs(text, Path::new("/opt/My App/other")));
        let packaged = "[Desktop Entry]\nExec=/opt/my-app/my-app %U\n";
        assert!(runs(packaged, Path::new("/opt/my-app/my-app")));
        let only_in_an_action = "[Desktop Entry]\nExec=\"/x\"\n[Desktop Action a]\nExec=\"/y\"\n";
        assert!(!runs(only_in_an_action, Path::new("/y")));
    }

    /// `desktop-file-validate`, when this machine has it, on an entry with
    /// actions.
    #[test]
    fn desktop_file_validate_accepts_it_when_present() {
        let tasks = [task("New window", &["--new"]), task("Open a b", &["a b"])];
        let text = Entry {
            name: "My App",
            exec: exec(Path::new("/opt/My App/app"), &[], Some("%U")),
            keys: vec![
                ("Terminal", "false".into()),
                ("Categories", "Utility;".into()),
            ],
            actions: &tasks,
        }
        .text();
        let dir = std::env::temp_dir().join(format!("rustx-desktop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let file = dir.join("my-app.desktop");
        std::fs::write(&file, &text).expect("written");
        let checked = std::process::Command::new("desktop-file-validate")
            .arg(&file)
            .output();
        let _ = std::fs::remove_dir_all(&dir);
        match checked {
            Ok(output) => assert!(
                output.status.success() && output.stdout.is_empty(),
                "desktop-file-validate: {}{}\n{text}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
            Err(_) => eprintln!("skipped: no desktop-file-validate"),
        }
    }
}

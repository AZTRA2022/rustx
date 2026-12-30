//! The shell this machine speaks, and a window to speak it in.
//!
//! Three things an application wants from a terminal: to know which
//! shell it is talking to, to run something in it and read what came
//! back, and to open a real terminal window where the user can carry
//! on by hand. A build tool, a deploy button, a "open a shell here" in
//! a file manager — all three are the same three calls.
//!
//! The shell is the platform's own, because that is the one the user's
//! profile, PATH and aliases belong to: PowerShell on Windows, `zsh`
//! on macOS, `bash` on Linux. None of them is installed by this crate
//! and none is assumed to exist without being looked for — [`shell`]
//! reports what was actually found, and every call that needs one
//! refuses by name when there is none.

use std::path::{Path, PathBuf};

use crate::error::OsError;

/// Which shell this platform speaks, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    /// What to call it in a sentence: `"pwsh"`, `"zsh"`, `"bash"`.
    pub name: String,
    /// The program itself, found on this machine.
    pub program: PathBuf,
    /// What comes before a script on its command line — `-Command` for
    /// PowerShell, `-c` for the Unix shells.
    pub run_flag: String,
}

/// What a command left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// What the program returned. `0` is success everywhere.
    pub code: i32,
    /// Everything it wrote to its standard output, trailing newline and
    /// all — trimming is the caller's business, because a program that
    /// prints a path is a program whose last line matters.
    pub out: String,
    /// And to its standard error. A command can fail with an empty
    /// `err` and succeed with a full one, so this is not the test for
    /// whether it worked: `code` is.
    pub err: String,
}

impl Output {
    /// Did it work?
    pub fn worked(&self) -> bool {
        self.code == 0
    }
}

/// The shell this platform speaks, as found on this machine.
pub fn shell() -> Result<Shell, OsError> {
    crate::platform::terminal::shell()
}

/// Run a script in this platform's shell and wait for it.
///
/// `at` is the directory it runs in; `None` means wherever this process
/// already is. The script is handed to the shell as one argument, so it
/// is the shell's own language — a pipeline, a `&&`, a loop — and not a
/// program name with arguments beside it.
///
/// # Nothing is shown
///
/// No window, no console, nothing on the screen: this is a script being
/// read by a program, not watched by a person. That has to be asked for
/// on Windows — an application is a GUI process and has no console, so
/// Windows gives every console program it starts a new one, and the
/// user sees a black rectangle appear in front of their window, take
/// focus and vanish. `CREATE_NO_WINDOW` is what stops it. [`open`] is
/// the call that deliberately does the opposite.
///
/// # It waits
///
/// On the thread it was called on. A page's handler runs on the thread
/// that draws, so a script that takes two seconds freezes the window
/// for two seconds — which is what `task` exists for:
///
/// ```ignore
/// task(async move {
///     let built = rustx::terminal::run("cargo build --release", Some(&project))?;
///     status.set(if built.worked() { "built" } else { "failed" }.to_string());
/// });
/// ```
///
/// And a script run this way must be one that does not ask: there is
/// nobody at the other end to answer it, so a prompt is a script that
/// never returns. A script that needs a person needs [`open`].
pub fn run(script: &str, at: Option<&Path>) -> Result<Output, OsError> {
    if script.trim().is_empty() {
        return Err(OsError::Platform(
            "there is no script to run — `run` was given an empty string".to_string(),
        ));
    }
    if let Some(directory) = at {
        in_a_directory(directory)?;
    }
    // The one call in this crate whose waiting was already documented,
    // and the reason the rest of them now say so too: a developer who
    // has not read the paragraph above sees a window that stopped
    // responding, not a call that is still running.
    crate::blocking::waiting("a script in the shell");
    crate::platform::terminal::run(script, at)
}

/// A line a running script wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Out(String),
    Err(String),
}

/// A script started by [`spawn`]: its lines as they come, and the means
/// to stop it. Dropping it does not stop the script; [`Running::kill`] does.
#[derive(Debug)]
pub struct Running {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<Line>,
}

impl Running {
    /// The lines written since the last call, without waiting.
    pub fn lines(&self) -> Vec<Line> {
        self.lines.try_iter().collect()
    }

    /// The next line, waiting for it; `None` once the script has closed
    /// both outputs.
    pub fn next_line(&self) -> Option<Line> {
        self.lines.recv().ok()
    }

    /// The process id, for the system's own tools.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Its exit code, if it has finished.
    pub fn finished(&mut self) -> Option<i32> {
        self.child
            .try_wait()
            .ok()
            .flatten()
            .map(|s| s.code().unwrap_or(-1))
    }

    /// Wait for it to end; its exit code (`-1` when a signal ended it).
    pub fn wait(mut self) -> Result<i32, OsError> {
        self.child
            .wait()
            .map(|s| s.code().unwrap_or(-1))
            .map_err(|e| OsError::Platform(format!("the script could not be waited for: {e}")))
    }

    /// Wait at most `limit`: its exit code, or `None` if it is still
    /// running (it is not stopped: [`Running::kill`] does that).
    pub fn wait_for(&mut self, limit: std::time::Duration) -> Option<i32> {
        let until = std::time::Instant::now() + limit;
        loop {
            if let Some(code) = self.finished() {
                return Some(code);
            }
            if std::time::Instant::now() >= until {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Stop it now.
    pub fn kill(mut self) -> Result<(), OsError> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        Ok(())
    }
}

/// Start a script in this platform's shell without waiting for it: its
/// output arrives line by line (a build's progress, a log), and it can be
/// stopped. Nothing is shown, as with [`run`]; its input is closed, so a
/// prompt ends it rather than hanging.
///
/// ```no_run
/// let build = rustx_os::terminal::spawn("cargo build", None)?;
/// while let Some(line) = build.next_line() {
///     println!("{line:?}");
/// }
/// println!("exit {}", build.wait()?);
/// # Ok::<(), rustx_os::OsError>(())
/// ```
pub fn spawn(script: &str, at: Option<&Path>) -> Result<Running, OsError> {
    use std::io::BufRead;
    use std::process::{Command, Stdio};
    if script.trim().is_empty() {
        return Err(OsError::Platform(
            "there is no script to run — `spawn` was given an empty string".to_string(),
        ));
    }
    if let Some(directory) = at {
        in_a_directory(directory)?;
    }
    let shell = shell()?;
    let mut command = Command::new(&shell.program);
    if cfg!(windows) {
        // As `run`: no profile banner, no prompt.
        command.arg("-NoProfile").arg("-NonInteractive");
    }
    command
        .arg(&shell.run_flag)
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up: see `run`.
        command.creation_flags(0x0800_0000);
    }
    if let Some(directory) = at {
        command.current_dir(directory);
    }
    let mut child = command
        .spawn()
        .map_err(|e| OsError::Platform(format!("{} could not be started: {e}", shell.name)))?;
    let (send, lines) = std::sync::mpsc::channel();
    let out = child
        .stdout
        .take()
        .map(|o| (Box::new(o) as Box<dyn std::io::Read + Send>, true));
    let err = child
        .stderr
        .take()
        .map(|e| (Box::new(e) as Box<dyn std::io::Read + Send>, false));
    for (pipe, is_out) in [out, err].into_iter().flatten() {
        let send = send.clone();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(pipe).lines().map_while(Result::ok) {
                let line = if is_out {
                    Line::Out(line)
                } else {
                    Line::Err(line)
                };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
    }
    Ok(Running { child, lines })
}

/// Open a terminal window, in this directory, and leave it to the user.
///
/// This returns as soon as the terminal has been started: it is a
/// window somebody else is now typing in, not a command this program
/// is waiting on.
pub fn open(at: &Path) -> Result<(), OsError> {
    in_a_directory(at)?;
    crate::platform::terminal::open(at)
}

/// A directory, and one that is there.
fn in_a_directory(path: &Path) -> Result<(), OsError> {
    if !path.exists() {
        return Err(OsError::File(format!("{} does not exist", path.display())));
    }
    if !path.is_dir() {
        return Err(OsError::File(format!(
            "{} is a file, and a terminal opens in a directory",
            path.display()
        )));
    }
    Ok(())
}

/// The first of these programs that is on this machine.
///
/// Read by every platform's own file: each has a list of the shells or
/// the terminals it would like, in the order it would like them, and
/// this is the part of the question that is the same everywhere.
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", target_os = "macos")),
    allow(dead_code)
)]
pub(crate) fn first_on_path(wanted: &[&str]) -> Option<(String, PathBuf)> {
    let path = std::env::var_os("PATH")?;
    for name in wanted {
        for directory in std::env::split_paths(&path) {
            for candidate in with_extensions(directory.join(name)) {
                if candidate.is_file() {
                    return Some(((*name).to_string(), candidate));
                }
            }
        }
    }
    None
}

/// The names one program can have on this platform.
///
/// On Windows a program on `PATH` is `pwsh.exe`, not `pwsh`, and the
/// list of what counts comes from `PATHEXT` — which is why this is not
/// simply `.exe`: a shell installed as a `.cmd` shim is how several
/// package managers install one.
fn with_extensions(base: PathBuf) -> Vec<PathBuf> {
    if !cfg!(windows) {
        return vec![base];
    }
    let mut tried = vec![base.clone()];
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string());
    for extension in extensions.split(';').filter(|each| !each.is_empty()) {
        let mut named = base.clone().into_os_string();
        named.push(extension);
        tried.push(PathBuf::from(named));
    }
    tried
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spawned_script_says_its_lines_and_can_be_stopped() {
        let Ok(shell) = shell() else { return };
        let script = if shell.name.contains("pwsh") || shell.name.contains("powershell") {
            "Write-Output one; [Console]::Error.WriteLine('two'); exit 3"
        } else {
            "echo one; echo two >&2; exit 3"
        };
        let running = spawn(script, None).unwrap();
        let mut seen = Vec::new();
        while let Some(line) = running.next_line() {
            seen.push(line);
        }
        assert!(seen.contains(&Line::Out("one".into())), "{seen:?}");
        assert!(seen.contains(&Line::Err("two".into())), "{seen:?}");
        assert_eq!(running.wait().unwrap(), 3);
        let mut long = spawn(
            if cfg!(windows) {
                "Start-Sleep 30"
            } else {
                "sleep 30"
            },
            None,
        )
        .unwrap();
        assert_eq!(long.wait_for(std::time::Duration::from_millis(100)), None);
        long.kill().unwrap();
    }

    #[test]
    fn a_directory_that_is_not_there_is_refused_by_name() {
        let said = open(Path::new("nowhere/at/all")).expect_err("no such directory");
        assert!(said.to_string().contains("all"), "got {said}");
    }

    #[test]
    fn a_file_is_not_a_directory_to_open_a_terminal_in() {
        let file = std::env::temp_dir().join(format!("rustx-terminal-{}.txt", std::process::id()));
        std::fs::write(&file, "x").expect("a file");
        let said = open(&file).expect_err("a file is not a directory");
        assert!(said.to_string().contains("directory"), "got {said}");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn an_empty_script_is_refused_rather_than_run() {
        let said = run("   ", None).expect_err("nothing to run");
        assert!(said.to_string().contains("empty"), "got {said}");
    }

    #[test]
    fn the_shell_this_machine_speaks_is_a_program_that_is_there() {
        // Every machine this is built on has one of the three. If it
        // does not, the refusal names it rather than panicking, and
        // that is the case being asserted.
        match shell() {
            Ok(found) => {
                assert!(
                    found.program.is_file(),
                    "`{}` is not a program on this machine",
                    found.program.display()
                );
                assert!(!found.name.is_empty());
                assert!(!found.run_flag.is_empty());
            }
            Err(said) => {
                let said = said.to_string();
                assert!(
                    said.contains("shell") || said.contains("platform"),
                    "a refusal should say what is missing: {said}"
                );
            }
        }
    }

    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_script_runs_and_hands_back_what_it_printed() {
        let Ok(_) = shell() else {
            return; // Said by the test above; nothing to run it with.
        };
        let found = run("echo rustx-was-here", None).expect("a shell to run it");
        assert!(found.worked(), "the script failed: {found:?}");
        assert!(
            found.out.contains("rustx-was-here"),
            "nothing came back: {found:?}"
        );
    }

    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_script_that_fails_says_so_in_its_code_and_not_by_an_error() {
        let Ok(_) = shell() else { return };
        // A command nothing has. The shell itself ran, so this is not an
        // `Err` -- it is an `Output` whose code is not zero, which is
        // the distinction the whole type exists to keep.
        let found = run("rustx-no-such-command-anywhere", None).expect("the shell ran");
        assert!(!found.worked(), "that should not have worked: {found:?}");
    }

    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_script_runs_where_it_was_told_to() {
        let Ok(_) = shell() else { return };
        let directory = std::env::temp_dir();
        let found = run(WORKING_DIRECTORY, Some(&directory)).expect("a shell");
        assert!(found.worked(), "the script failed: {found:?}");
        // Les deux noms du meme dossier : `temp_dir()` peut rendre la
        // forme courte 8.3 (`RUNNER~1`) quand le shell imprime la forme
        // longue (`runneradmin`), et comme texte elles ne se ressemblent
        // pas du tout.
        let long = |path: &std::path::Path| -> String {
            std::fs::canonicalize(path)
                .unwrap_or_else(|_| path.to_path_buf())
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_lowercase()
        };
        let said = long(std::path::Path::new(found.out.trim()));
        let said = said.trim_end_matches(['/', '\\']);
        let wanted = long(&directory);
        let wanted = wanted.trim_end_matches(['/', '\\']);
        assert!(
            said.contains(wanted) || wanted.contains(said),
            "ran in {said}, not {wanted}"
        );
    }

    #[cfg(target_os = "windows")]
    const WORKING_DIRECTORY: &str = "Write-Output (Get-Location).Path";
    #[cfg(not(target_os = "windows"))]
    const WORKING_DIRECTORY: &str = "pwd";
}

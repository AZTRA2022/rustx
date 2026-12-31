//! A language server of our own, downstream of this one.
//!
//! `rustx-lsp` answers what it knows — where the compiler refused a page
//! — and asks `rust-analyzer` for the rest. That makes it a client too,
//! and the failures of a client are its own: an answer that belongs to
//! another question, a notification in the middle of one, a child that
//! was never installed, a child that died while the editor was open.
//!
//! Three rules hold it together. Every question carries an id of this
//! client's own, so an answer is matched rather than assumed: a thread
//! reads everything the server says and hands each answer to the
//! question waiting for it. A question has a deadline and can be given
//! up on — a keystroke must never wait on a server that stopped
//! answering. And nothing here is an error the editor hears about: no
//! server in front means no completion, which is exactly what a fresh
//! machine has.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use crate::{json, rpc};

/// How long a question waits before it is answered with nothing.
///
/// Three seconds, which sounds long for a keystroke and is not: an
/// editor asks and draws when the answer comes, and `rust-analyzer`
/// takes its time on the first questions of a session. At a second and
/// a half, measured, the first hover of a page was lost every time.
const PATIENCE: Duration = Duration::from_millis(3000);

/// How long the handshake waits. Nobody is typing through it, and a
/// server that has just started has a manifest to read.
const HANDSHAKE: Duration = Duration::from_secs(20);

/// How long a second attempt waits.
///
/// There is a second attempt because the first question of a session is
/// answered `null`, or not at all: a workspace is still loading, a file
/// has just been handed over, and `rust-analyzer` says so by saying
/// nothing. Waiting this long on the *first* question would hang an
/// editor on every keystroke; waiting it on the second costs nothing,
/// because the second only happens when the first came back empty.
const AGAIN: Duration = Duration::from_secs(12);

/// A language server this one talks to.
///
/// Shared: the loop that reads the editor tells it every change, and the
/// thread that answers the editor's questions asks it things, at the same
/// time. Every method takes `&self`; a question holds no lock while it
/// waits, so a slow answer never holds up a `didChange`.
pub struct Server {
    state: std::sync::Mutex<State>,
    shared: Arc<Shared>,
}

/// What a restart replaces.
struct State {
    link: Arc<Link>,
    child: Option<Child>,
    command: Option<(String, Vec<String>)>,
    /// The project it was started in, if it was told one.
    root: Option<String>,
    /// The manifests named in the handshake, so a restart can name them
    /// again. Lost, a restarted `rust-analyzer` analyses nothing and
    /// answers every question with silence — indistinguishable from the
    /// death that `restart` was supposed to recover from.
    linked: Vec<std::path::PathBuf>,
    /// What the editor said it can do, filtered to what this server can
    /// carry back (see `capabilities_for`); named again on a restart.
    capabilities: String,
}

/// One pair of streams to the server, and the questions waiting on it.
struct Link {
    output: std::sync::Mutex<Box<dyn Write + Send>>,
    pending: std::sync::Mutex<Pending>,
    /// Ids are counted per pair of streams: a restarted server is a new
    /// conversation, which starts at its handshake, number one.
    next_id: AtomicI64,
}

/// The questions in flight, by id, and the answers nobody has asked for
/// yet.
#[derive(Default)]
struct Pending {
    waiting: HashMap<i64, mpsc::Sender<String>>,
    /// An answer read before its question was registered — a test's
    /// canned stream is read all at once — or after its asker gave up.
    /// Bounded: the second kind is never claimed.
    unclaimed: VecDeque<(i64, String)>,
    /// The server closed its output: nothing more will come.
    closed: bool,
}

/// What outlives a restart.
#[derive(Default)]
struct Shared {
    /// Everything written to it, which is what a test reads back and
    /// what makes a session legible when one goes wrong.
    ///
    /// Bounded. Every keystroke sends the whole generated Rust of the
    /// page downstream, so an unbounded record of that is a process that
    /// grows by the size of the file for every character typed: twelve
    /// hours of editing a four-hundred-line page came to hundreds of
    /// megabytes of text nobody was ever going to read. The oldest is
    /// dropped, because what a failure is diagnosed from is the end of
    /// the conversation.
    sent: std::sync::Mutex<String>,
    /// Where `rust-analyzer`'s own diagnostics go, once somebody listens.
    diagnostics: std::sync::Mutex<Option<mpsc::Sender<String>>>,
    /// Diagnostics that came before anybody listened, the latest few.
    early: std::sync::Mutex<VecDeque<String>>,
    /// The version of the real text of each file, by URI. A question
    /// about an expression swaps a file built for it in and back out,
    /// and what `rust-analyzer` says about that file is about a text
    /// nobody wrote.
    real: std::sync::Mutex<HashMap<String, i64>>,
}

/// How much of the conversation with the downstream server is kept.
///
/// A quarter of a megabyte: more than enough for the handshake and the
/// last few exchanges, which is what anybody reads, and small enough
/// that it is not a leak.
const KEPT: usize = 256 * 1024;

/// How many answers nobody asked for are kept.
const UNCLAIMED: usize = 64;

/// How often a waiting question looks at whether it was cancelled.
const GLANCE: Duration = Duration::from_millis(25);

thread_local! {
    /// Whether the question being answered on this thread has been given
    /// up on. Set by the thread that answers the editor, for each
    /// question, through `abandoning`.
    static ABANDONED: std::cell::RefCell<Option<Box<dyn Fn() -> bool>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `what`, during which any question this thread asks downstream
/// stops waiting as soon as `abandoned` says so — and is cancelled
/// downstream too, rather than left for `rust-analyzer` to finish.
pub fn abandoning<T>(abandoned: impl Fn() -> bool + 'static, what: impl FnOnce() -> T) -> T {
    ABANDONED.with(|slot| *slot.borrow_mut() = Some(Box::new(abandoned)));
    let out = what();
    ABANDONED.with(|slot| *slot.borrow_mut() = None);
    out
}

fn abandoned() -> bool {
    ABANDONED.with(|slot| slot.borrow().as_ref().is_some_and(|check| check()))
}

impl Link {
    /// Read everything the server says, on a thread of its own, and route
    /// it: an answer to the question waiting for it, a request answered
    /// at once, diagnostics to whoever listens, the rest dropped.
    ///
    /// Dropped rather than queued: a channel that kept every
    /// notification between two questions grew by every
    /// `publishDiagnostics` of every keystroke.
    fn over(
        input: Box<dyn BufRead + Send>,
        output: Box<dyn Write + Send>,
        shared: &Arc<Shared>,
    ) -> Arc<Self> {
        let link = Arc::new(Self {
            output: std::sync::Mutex::new(output),
            pending: std::sync::Mutex::new(Pending::default()),
            next_id: AtomicI64::new(0),
        });
        let reading = Arc::downgrade(&link);
        let shared = Arc::clone(shared);
        std::thread::spawn(move || {
            let mut input = input;
            // One reader over the whole stream, and not one per message:
            // a reader built for each message keeps a buffer of its own,
            // and whatever it read past the end of that message would go
            // with it. `rust-analyzer` answers two messages in one write
            // often enough that this was a dropped answer every time.
            let mut frames = rpc::Frames::over(&mut *input);
            while let Some(message) = frames.message() {
                let Some(link) = reading.upgrade() else {
                    return;
                };
                link.route(message, &shared);
            }
            if let Some(link) = reading.upgrade()
                && let Ok(mut pending) = link.pending.lock()
            {
                pending.closed = true;
                // Every waiting question hears that nothing will come.
                pending.waiting.clear();
            }
        });
        link
    }

    fn route(&self, message: String, shared: &Shared) {
        if let Some(method) = json::field(&message, "method") {
            // A request from the server, which waits for an answer it
            // would otherwise never get. Nothing it asks is something this
            // client offers, so the answer is `null` — said, rather than
            // left to time out.
            if let Some(id) = raw_id(&message) {
                self.write(
                    &format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":null}}"),
                    shared,
                );
                return;
            }
            if method == "textDocument/publishDiagnostics" && shared.current(&message) {
                let listening = shared.diagnostics.lock().ok().and_then(|held| held.clone());
                match listening {
                    Some(listening) => {
                        let _ = listening.send(message);
                    }
                    None => {
                        if let Ok(mut early) = shared.early.lock() {
                            early.push_back(message);
                            while early.len() > UNCLAIMED {
                                early.pop_front();
                            }
                        }
                    }
                }
            }
            return;
        }
        let Some(id) = json::number(&message, "id") else {
            return;
        };
        traced(|| format!("#{id} → {message}"));
        let Ok(mut pending) = self.pending.lock() else {
            return;
        };
        match pending.waiting.remove(&id) {
            Some(asker) => {
                let _ = asker.send(message);
            }
            None => {
                pending.unclaimed.push_back((id, message));
                while pending.unclaimed.len() > UNCLAIMED {
                    pending.unclaimed.pop_front();
                }
            }
        }
    }

    fn write(&self, body: &str, shared: &Shared) {
        traced(|| format!("→ {body}"));
        if let Ok(mut sent) = shared.sent.lock() {
            use std::fmt::Write as _;
            let _ = write!(sent, "Content-Length: {}\r\n\r\n{body}", body.len());
            if sent.len() > KEPT {
                // At a character boundary, or the `String` would not be one.
                let mut from = sent.len() - KEPT;
                while from < sent.len() && !sent.is_char_boundary(from) {
                    from += 1;
                }
                sent.drain(..from);
            }
        }
        if let Ok(mut output) = self.output.lock() {
            rpc::write(&mut *output, body);
            let _ = output.flush();
        }
    }
}

impl Shared {
    /// Whether a `publishDiagnostics` is about the text the server really
    /// holds, and not a file built for one question.
    fn current(&self, message: &str) -> bool {
        let Some(version) = json::number(message, "version") else {
            // A server that does not say which version: taken as it is.
            return true;
        };
        let Some(uri) = json::field(message, "uri") else {
            return false;
        };
        self.real
            .lock()
            .map(|real| real.get(&uri).is_none_or(|&known| known == version))
            .unwrap_or(true)
    }
}

/// The id of a message as it was written, number or string.
fn raw_id(message: &str) -> Option<String> {
    let value = crate::wire::parse(message)?;
    match value.get("id") {
        crate::wire::Value::Text(text) => Some(format!("\"{}\"", json::escape(text))),
        other => other.as_i64().map(|id| id.to_string()),
    }
}

impl Server {
    /// A server over two streams, whatever they are.
    ///
    /// Reading is done on a thread of its own: the point of a deadline
    /// is that the thread which waits is not the one the editor is
    /// talking to.
    pub fn over(input: Box<dyn BufRead + Send>, output: Box<dyn Write + Send>) -> Self {
        let shared = Arc::new(Shared::default());
        let link = Link::over(input, output, &shared);
        Self {
            state: std::sync::Mutex::new(State {
                link,
                child: None,
                command: None,
                root: None,
                linked: Vec::new(),
                capabilities: String::from("{}"),
            }),
            shared,
        }
    }

    /// Start `command` and hold it, or `None` if there is nothing to
    /// hold.
    ///
    /// `None` covers both "not installed" and "installed but did not
    /// answer", because the editor does the same thing in either case.
    pub fn start(command: &str) -> Option<Self> {
        Self::start_with(command, &[])
    }

    /// The same, in the project the editor said it had opened.
    ///
    /// `rust-analyzer` analyses a workspace, and without one it analyses
    /// nothing: a server started with no root answers every question
    /// with silence, which looks exactly like a server that is not
    /// installed. The editor names the root in its own `initialize`, so
    /// that is the one to pass on.
    pub fn start_in(
        command: &str,
        root: Option<&str>,
        linked: &[std::path::PathBuf],
    ) -> Option<Self> {
        Self::start_for(command, root, linked, "{}")
    }

    /// The same, passing on what the editor can do: `capabilities` is
    /// what `capabilities_for` made of the editor's own.
    pub fn start_for(
        command: &str,
        root: Option<&str>,
        linked: &[std::path::PathBuf],
        capabilities: &str,
    ) -> Option<Self> {
        let shared = Arc::new(Shared::default());
        let state = Self::started(&shared, command, &[], root, linked, capabilities)?;
        Some(Self {
            state: std::sync::Mutex::new(state),
            shared,
        })
    }

    /// The same, for a server that is started with arguments.
    pub fn start_with(command: &str, arguments: &[&str]) -> Option<Self> {
        let shared = Arc::new(Shared::default());
        let state = Self::started(&shared, command, arguments, None, &[], "{}")?;
        Some(Self {
            state: std::sync::Mutex::new(state),
            shared,
        })
    }

    fn started(
        shared: &Arc<Shared>,
        command: &str,
        arguments: &[&str],
        root: Option<&str>,
        linked: &[std::path::PathBuf],
        capabilities: &str,
    ) -> Option<State> {
        let mut child = Command::new(command)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let input = BufReader::new(child.stdout.take()?);
        let output = child.stdin.take()?;
        let link = Link::over(Box::new(input), Box::new(output), shared);
        // The handshake is the one question worth waiting for: a server
        // that has just been started has a process to create and a
        // manifest to read, and a keystroke is not waiting on this one.
        let answer = Self::asked_on(
            &link,
            shared,
            "initialize",
            &handshake_with(root, linked, capabilities),
            HANDSHAKE,
        );
        if answer.is_none() {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        Self::told_on(&link, shared, "initialized", "{}");
        Some(State {
            link,
            child: Some(child),
            command: Some((
                command.to_string(),
                arguments
                    .iter()
                    .map(|argument| argument.to_string())
                    .collect(),
            )),
            root: root.map(str::to_string),
            linked: linked.to_vec(),
            capabilities: capabilities.to_string(),
        })
    }

    /// Have `rust-analyzer`'s own diagnostics sent to `to`, each one the
    /// whole `publishDiagnostics` notification as it came. Only those
    /// about the real text of a file: see `tell_real`.
    pub fn diagnostics_to(&self, to: mpsc::Sender<String>) {
        if let Ok(mut held) = self.shared.diagnostics.lock() {
            if let Ok(mut early) = self.shared.early.lock() {
                for message in early.drain(..) {
                    let _ = to.send(message);
                }
            }
            *held = Some(to);
        }
    }

    /// Ask, and wait for the answer to that question.
    ///
    /// Never longer than `PATIENCE`, and no longer than the question is
    /// wanted: a question given up on is cancelled downstream too.
    pub fn ask(&self, method: &str, params: &str) -> Option<String> {
        self.asked_or_revived(method, params, PATIENCE, false)
    }

    /// Ask again, waiting longer, after an answer that said nothing.
    pub fn ask_again(&self, method: &str, params: &str) -> Option<String> {
        self.asked_or_revived(method, params, AGAIN, false)
    }

    fn link(&self) -> Option<Arc<Link>> {
        self.state.lock().ok().map(|state| Arc::clone(&state.link))
    }

    /// Ask, and if the server has died mid-session, restart it and ask
    /// once more before giving up.
    ///
    /// `rust-analyzer` stopping was the whole bug report: it died once,
    /// silently, and every question for the rest of the session came
    /// back empty — a developer reached for completion, got nothing,
    /// and the only fix anybody found was reloading the editor window.
    /// The stream closing, rather than merely going quiet, is what tells
    /// the two apart: a slow server still has a thread reading its
    /// stdout, a dead one does not. `already_revived` stops this from
    /// trying forever against a server that keeps dying.
    fn asked_or_revived(
        &self,
        method: &str,
        params: &str,
        patience: Duration,
        already_revived: bool,
    ) -> Option<String> {
        let link = self.link()?;
        match Self::asking(&link, &self.shared, method, params, patience) {
            Asked::Answered(answer) => Some(answer),
            Asked::Gone if !already_revived => {
                traced(|| format!("{method} found the server gone; restarting"));
                if self.restart() {
                    self.asked_or_revived(method, params, patience, true)
                } else {
                    None
                }
            }
            Asked::Gone | Asked::Nothing => None,
        }
    }

    fn asked_on(
        link: &Link,
        shared: &Shared,
        method: &str,
        params: &str,
        patience: Duration,
    ) -> Option<String> {
        match Self::asking(link, shared, method, params, patience) {
            Asked::Answered(answer) => Some(answer),
            _ => None,
        }
    }

    fn asking(
        link: &Link,
        shared: &Shared,
        method: &str,
        params: &str,
        patience: Duration,
    ) -> Asked {
        // Not even asked, when nobody wants the answer any more.
        if abandoned() {
            return Asked::Nothing;
        }
        let id = link.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let (to, answer) = mpsc::channel();
        {
            let Ok(mut pending) = link.pending.lock() else {
                return Asked::Nothing;
            };
            if let Some(at) = pending.unclaimed.iter().position(|(held, _)| *held == id) {
                // Written as a question still, so the record of the
                // conversation is the conversation.
                let (_, message) = pending.unclaimed.remove(at).unwrap_or_default();
                drop(pending);
                link.write(&request(id, method, params), shared);
                return Asked::Answered(message);
            }
            if pending.closed {
                return Asked::Gone;
            }
            pending.waiting.insert(id, to);
        }
        link.write(&request(id, method, params), shared);

        let started = Instant::now();
        loop {
            match answer.recv_timeout(GLANCE) {
                Ok(message) => {
                    traced(|| format!("{method} #{id} answered"));
                    return Asked::Answered(message);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Asked::Gone,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let late = started.elapsed() >= patience;
                    if late || abandoned() {
                        traced(|| {
                            format!(
                                "{method} #{id} {}",
                                if late {
                                    "got nothing in time"
                                } else {
                                    "was cancelled"
                                }
                            )
                        });
                        if let Ok(mut pending) = link.pending.lock() {
                            pending.waiting.remove(&id);
                        }
                        // Not left running: a question nobody waits for
                        // is work `rust-analyzer` does before the next.
                        link.write(
                            &format!(
                                "{{\"jsonrpc\":\"2.0\",\"method\":\"$/cancelRequest\",\
                                 \"params\":{{\"id\":{id}}}}}"
                            ),
                            shared,
                        );
                        return Asked::Nothing;
                    }
                }
            }
        }
    }

    /// The project this server was started in, if it was told one.
    pub fn root(&self) -> Option<String> {
        self.state.lock().ok().and_then(|state| state.root.clone())
    }

    /// Whether the child is still running.
    ///
    /// A server over plain streams — a test, or a client with no
    /// process to watch — has no child to ask and is always alive as
    /// far as this is concerned; whether it still answers is for `ask`
    /// to find out. A server with a child reports what the operating
    /// system reports, which is how a death between two keystrokes is
    /// told apart from a question that is merely slow.
    pub fn alive(&self) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        match state.child.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => true,
        }
    }

    /// Say something that has no answer.
    pub fn tell(&self, method: &str, params: &str) {
        if let Some(link) = self.link() {
            Self::told_on(&link, &self.shared, method, params);
        }
    }

    /// The same, for a `didOpen` or `didChange` carrying the real text of
    /// a file: its version is the one whose diagnostics count.
    pub fn tell_real(&self, method: &str, params: &str) {
        if let (Some(uri), Some(version)) =
            (json::field(params, "uri"), json::number(params, "version"))
            && let Ok(mut real) = self.shared.real.lock()
        {
            real.insert(uri, version);
        }
        self.tell(method, params);
    }

    fn told_on(link: &Link, shared: &Shared, method: &str, params: &str) {
        link.write(
            &format!(
                "{{\"jsonrpc\":\"2.0\",\"method\":\"{}\",\"params\":{params}}}",
                json::escape(method)
            ),
            shared,
        );
    }

    /// Start the child again, after it died.
    ///
    /// A server over plain streams cannot be restarted — there is no
    /// command to run — and says so by answering `false`. The project
    /// root and the manifests named at the first handshake are named
    /// again, not dropped: a restart that forgot them would come back
    /// up analysing nothing, which answers every question with the same
    /// silence as the death it was meant to recover from.
    pub fn restart(&self) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        let Some((command, arguments)) = state.command.clone() else {
            return false;
        };
        if let Some(child) = state.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let (root, linked, capabilities) = (
            state.root.clone(),
            state.linked.clone(),
            state.capabilities.clone(),
        );
        match Self::started(
            &self.shared,
            &command,
            &arguments,
            root.as_deref(),
            &linked,
            &capabilities,
        ) {
            Some(fresh) => {
                *state = fresh;
                true
            }
            None => false,
        }
    }

    /// Everything written to the server so far.
    pub fn written(&self) -> String {
        self.shared
            .sent
            .lock()
            .map(|sent| sent.clone())
            .unwrap_or_default()
    }
}

/// How a question ended.
enum Asked {
    Answered(String),
    /// The server's output closed: it died.
    Gone,
    /// Nothing in time, or nobody wanted it any more.
    Nothing,
}

fn request(id: i64, method: &str, params: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{}\",\"params\":{params}}}",
        json::escape(method)
    )
}

impl Drop for Server {
    /// A server per window, and a child per server: one left behind is a
    /// `rust-analyzer` indexing a project nobody has open.
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.lock()
            && let Some(child) = state.child.as_mut()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The `initialize` a client sends, naming the project it has open.
///
/// Its own function because it is the one message whose contents decide
/// whether anything downstream works at all: `rust-analyzer` analyses a
/// workspace, and a handshake that names none leaves it analysing
/// nothing — which is indistinguishable, from the editor, from a server
/// that was never installed.
pub fn handshake(root: Option<&str>, linked: &[std::path::PathBuf]) -> String {
    handshake_with(root, linked, "{}")
}

/// What of the editor's `capabilities` is passed on to `rust-analyzer`.
///
/// Sent `{}`, `rust-analyzer` assumed a client with no markdown, no
/// snippets and no `completionItem/resolve` — so it never offered a
/// completion that brings its own `use`, and the resolve path of this
/// server never ran. The editor's `textDocument` capabilities are what
/// a question is asked with, and are passed on as they are. Everything
/// else is left out, because this server would have to answer for it:
/// `workspace` (configuration requests, file watching, applying edits),
/// `window` (progress requests) and `experimental` (rust-analyzer's own
/// extensions). Positions are counted in UTF-16, as everywhere here.
pub fn capabilities_for(editor: &str) -> String {
    let text_document = crate::json::object_field(editor, "textDocument").unwrap_or("{}");
    // Diagnostics are pushed, because this server routes what is pushed
    // to the page (see `diagnosing`); a server told it may wait to be
    // asked would be asked by nobody.
    let text_document = if crate::json::object_field(text_document, "diagnostic").is_some() {
        crate::json::replace_field(text_document, "diagnostic", '{', '}', "null")
    } else {
        text_document.to_string()
    };
    format!(
        "{{\"textDocument\":{text_document},\"general\":{{\"positionEncodings\":[\"utf-16\"]}}}}"
    )
}

/// The handshake, with the capabilities to claim.
pub fn handshake_with(
    root: Option<&str>,
    linked: &[std::path::PathBuf],
    capabilities: &str,
) -> String {
    // The projects to load, named outright. `rust-analyzer` would
    // otherwise look for them itself and find the application, whose
    // pages are included from inside a macro expansion and therefore
    // belong to no file it can answer about.
    let projects: Vec<String> = linked
        .iter()
        .map(|manifest| {
            let path = manifest.to_string_lossy().replace('\\', "/");
            format!("\"{}\"", json::escape(&path))
        })
        .collect();
    let options = format!(",\"initializationOptions\":{}", options(&projects));
    match root {
        Some(root) => format!(
            "{{\"processId\":null,\"rootUri\":\"{}\",\"workspaceFolders\":\r
             [{{\"uri\":\"{}\",\"name\":\"rustx\"}}],\"capabilities\":{capabilities}{options}}}",
            json::escape(root),
            json::escape(root)
        ),
        None => format!(
            "{{\"processId\":null,\"rootUri\":null,\"capabilities\":{capabilities}{options}}}"
        ),
    }
}

/// The settings `rust-analyzer` is started with: the projects to load,
/// and the one directory every application's checks are built in (see
/// `crate_for_pages::shared_target`).
fn options(projects: &[String]) -> String {
    let target = crate::crate_for_pages::shared_target()
        .map(|directory| {
            format!(
                ",\"cargo\":{{\"targetDir\":\"{}\"}}",
                json::escape(&directory.to_string_lossy().replace('\\', "/"))
            )
        })
        .unwrap_or_default();
    format!("{{\"linkedProjects\":[{}]{target}}}", projects.join(","))
}

/// Say what passed, when asked to.
///
/// `RUSTX_LSP_TRACE=1` and the whole conversation with the downstream
/// server goes to stderr, which the editor shows on its output channel.
/// Written because a session that answered nothing could not be told
/// apart from a session that was never asked, and the difference took an
/// afternoon of probing to find.
///
/// `what` is only built when tracing is on: a message can be a whole file
/// (`didOpen`), formatted for nothing on every exchange otherwise.
fn traced(what: impl FnOnce() -> String) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("RUSTX_LSP_TRACE").is_some()) {
        let what: String = what().chars().take(400).collect();
        eprintln!("rustx-lsp: {what}");
    }
}

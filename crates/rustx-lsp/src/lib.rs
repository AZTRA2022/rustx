//! What an editor asks about a `.rsx`.
//!
//! A language server, small on purpose: it compiles the file the editor
//! is holding and says where the compiler refused it, in the
//! coordinates of the `.rsx` — which is where `CompileError` already
//! points, because §7.3 asks the compiler to keep them.
//!
//! What it does not do yet is the other half of §7.7: completion,
//! hovers and definitions, which come from putting `rust-analyzer`
//! behind this same server and translating its answers back through the
//! position map. That is its own plan.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

pub mod crate_for_pages;
pub mod diagnostics;
pub mod documents;
pub mod downstream;
pub mod inside;
pub mod json;
pub mod libraries;

pub mod picked;
pub mod rpc;
pub mod shadow;
pub mod suggest;
pub mod wire;

/// How many times this process has handed a page to the compiler.
///
/// A hook for tests: one change must cost one compile, and the only way
/// to know that it does is to count.
pub fn compiles() -> usize {
    COMPILES.load(std::sync::atomic::Ordering::SeqCst)
}

static COMPILES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Compile a page, counted.
pub(crate) fn transpile(
    source: &str,
) -> Result<rustx_compiler::transpile::Transpiled, Vec<rustx_compiler::error::CompileError>> {
    COMPILES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // Every mistake, one per markup region: two independent ones are two
    // underlines, not one fix–save–see loop each.
    rustx_compiler::transpile::transpile_all(source)
}

/// Do something that reads a half-typed page, and survive it.
///
/// Every one of these is reached from a keystroke, on text that is
/// mid-edit and therefore not valid anything. The compiler is called on
/// that text — to underline it, to write the shadow, to find the region
/// around the cursor — and a compiler that panics on a half-written tag
/// would take this process with it. A server that died once underlines
/// nothing for the rest of the session, in every file, with no message
/// saying why: the one failure a developer cannot work around and cannot
/// diagnose.
///
/// So nothing a message handler computes is allowed to escape. `None`
/// means "that could not be worked out", which every caller here
/// already had to handle.
pub fn safely<T>(what: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(what)).ok()
}

/// Answer an editor until it says goodbye.
///
/// Reading and writing are given in, so that a session is a test: a
/// stream of messages in, a stream of answers out, and no editor
/// needed to know whether the right line was underlined.
pub fn serve(input: &mut impl BufRead, output: &mut (impl Write + Send)) {
    // Whoever built the server built `rust-analyzer` too, or did not.
    // Both are ordinary, and only one of them has completion in it.
    //
    // It is not started here: `rust-analyzer` analyses a workspace, and
    // which workspace is open is something only the editor knows, in the
    // `initialize` it is about to send. Started without one it analyses
    // nothing and answers every question with silence, which looks
    // exactly like a server that was never installed.
    let named =
        std::env::var("RUSTX_RUST_ANALYZER").unwrap_or_else(|_| "rust-analyzer".to_string());
    answer(input, output, Downstream::Start(named, "{}".to_string()));
}

/// The same, with the downstream server handed in.
///
/// That is what makes a session a test: `rust-analyzer` is a process
/// somewhere on a developer's machine, and what this has to get right —
/// which position is asked about, which answer comes back, which file
/// the answer names — is the translation, not the process.
pub fn serve_with(
    input: &mut impl BufRead,
    output: &mut (impl Write + Send),
    downstream: Option<downstream::Server>,
) {
    answer(
        input,
        output,
        match downstream {
            Some(server) => Downstream::Held(Arc::new(server)),
            None => Downstream::None,
        },
    );
}

/// The server downstream, or the way to get one.
enum Downstream {
    Held(Arc<downstream::Server>),
    /// A command to start, once the editor has said which project it has
    /// open, and the capabilities to start it with.
    Start(String, String),
    None,
}

impl Downstream {
    /// Whether there is a server to be had at all.
    ///
    /// Asked at the handshake, when the first page has not been opened
    /// yet and there is nothing to analyse: what the editor needs then
    /// is only whether to promise completion.
    fn exists(&self) -> bool {
        match self {
            Self::Held(_) => true,
            Self::None => false,
            Self::Start(command, _) => std::process::Command::new(command)
                .arg("--version")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success()),
        }
    }

    /// Start it, if it has not been started, for the application that
    /// owns `page`.
    ///
    /// One application, not every application of the workspace. Six
    /// crates of the same name, loading at once, left `rust-analyzer`
    /// answering `null` to everything; the single one it was proved
    /// against answers in seconds. And it is started at the first page
    /// opened rather than at the handshake, because that is the first
    /// moment anything says which application is being worked on.
    fn ready_for(&mut self, page: &std::path::Path) {
        if let Self::Start(command, capabilities) = self {
            let application = crate_for_pages::application_of(page);
            let linked: Vec<std::path::PathBuf> = application
                .as_deref()
                .and_then(crate_for_pages::written_for)
                .into_iter()
                .collect();
            if linked.is_empty() {
                // Nothing to read yet — the application has never been
                // built. Asked again at the next page opened.
                return;
            }
            let root = application
                .as_deref()
                .map(shadow::uri_of)
                .unwrap_or_else(|| "file:///".to_string());
            let root = Some(root.as_str());
            *self = match downstream::Server::start_for(command, root, &linked, capabilities) {
                Some(server) => {
                    eprintln!(
                        "rustx: completion, hovers and definitions come from `{command}`, \r
                         reading {}.",
                        linked
                            .first()
                            .map(|manifest| manifest.to_string_lossy().to_string())
                            .unwrap_or_else(|| "nothing".to_string())
                    );
                    Self::Held(Arc::new(server))
                }
                // Said out loud, on the channel the editor shows: a
                // developer whose completion is missing has no other way
                // to find out that the server it comes from was never
                // there. Which is exactly how the first install of this
                // extension went.
                None => {
                    eprintln!(
                        "rustx: `{command}` did not start or did not answer, so there is no \
                         completion, no hover and no go-to-definition. Install it \
                         (`rustup component add rust-analyzer`) or say where it is with \
                         `rustx.rustAnalyzer.path`. Mistakes are still underlined."
                    );
                    Self::None
                }
            };
        }
    }

    /// The server downstream, restarting it first if it died.
    ///
    /// `rust-analyzer` can die without the window closing — out of
    /// memory, a panic on reloading a workspace, a kill to free a
    /// machine — and answering nothing forever after that is what a
    /// developer sees as the LSP "faltering": completion, hovers and
    /// definitions silently stop, with no sign of why. A dead child is
    /// restarted instead, and every file already open is told again —
    /// the fresh process otherwise knows nothing until the next
    /// keystroke sends a `didChange` it has no file to apply it to.
    fn held(&mut self, shadows: &Shadows) -> Option<Arc<downstream::Server>> {
        if let Self::Held(server) = self
            && !server.alive()
        {
            if server.restart() {
                for shadow in shadows.values() {
                    server.tell_real(
                        "textDocument/didOpen",
                        &shadow::told(shadow, "textDocument/didOpen"),
                    );
                }
            } else {
                *self = Self::None;
            }
        }
        match self {
            Self::Held(server) => Some(Arc::clone(server)),
            _ => None,
        }
    }
}

/// A page to compile, numbered so that only the latest of a document is
/// ever applied.
struct Job {
    uri: String,
    ticket: u64,
    text: String,
}

/// A page compiled: its underlines have gone out already, and this is
/// the shadow, if the page made one, for the loop to hand downstream.
struct Done {
    uri: String,
    ticket: u64,
    shadow: Option<Arc<shadow::Shadow>>,
}

/// The shadow of each open page, by the page's URI.
type Shadows = HashMap<String, Arc<shadow::Shadow>>;

/// What the editor has been told about each page, from both sources.
#[derive(Default)]
struct Published {
    /// The compiler's underlines.
    compiler: HashMap<String, Vec<diagnostics::Diagnostic>>,
    /// `rust-analyzer`'s, already put back in the page.
    analyzer: HashMap<String, Vec<String>>,
    /// Each shadow's URI: the page it stands in for, the shadow, and the
    /// page's text it was compiled from.
    pages: HashMap<String, (String, Arc<shadow::Shadow>, Arc<str>)>,
}

impl Published {
    /// Everything there is to say about `uri`, said.
    ///
    /// `rust-analyzer`'s diagnostics only while the page compiles: when
    /// it does not, the shadow is the last text that did, and a type
    /// error in it is about lines that may have moved since.
    fn publish(&self, out: &mut impl Write, uri: &str) {
        let found = self.compiler.get(uri).map(Vec::as_slice).unwrap_or(&[]);
        let analyzer = match self.analyzer.get(uri) {
            Some(theirs) if found.is_empty() => theirs.as_slice(),
            _ => &[],
        };
        rpc::write(out, &diagnostics::notification_with(uri, found, analyzer));
    }

    fn forget(&mut self, uri: &str) {
        self.compiler.remove(uri);
        self.analyzer.remove(uri);
        self.pages.retain(|_, (page, _, _)| page != uri);
    }
}

/// What the threads of one session share.
struct Common<'a, W> {
    output: &'a Mutex<&'a mut W>,
    latest: &'a Latest,
    published: &'a Mutex<Published>,
    /// Questions sent to the answering thread and not yet answered, and
    /// those of them the editor has since cancelled.
    queued: Arc<Mutex<HashSet<String>>>,
    cancelled: Arc<Mutex<HashSet<String>>>,
    /// The editor said `exit`: nothing is waited for any more.
    closing: Arc<AtomicBool>,
    /// The session is over: the threads that wait on something else
    /// stop.
    finished: AtomicBool,
}

/// The latest ticket handed out per open document. A compile whose
/// ticket is not the latest one describes a text no longer on screen.
type Latest = std::sync::Mutex<std::collections::HashMap<String, u64>>;

/// Compile pages, off the thread that reads the editor.
///
/// The compiler takes seconds on a large page in a debug build, and
/// while it ran nothing else was read: not the next keystroke, not a
/// completion about the markup that needs no compile at all. Each page
/// is compiled once, and that one result gives both the underlines and
/// the shadow. Jobs already queued for the same document are folded
/// into the last one.
fn compiling<W: Write>(jobs: &mpsc::Receiver<Job>, done: &mpsc::Sender<Done>, common: &Common<W>) {
    let latest = common.latest;
    while let Ok(first) = jobs.recv() {
        let mut batch = vec![first];
        while let Ok(more) = jobs.try_recv() {
            batch.push(more);
        }
        let last: std::collections::HashMap<String, u64> = batch
            .iter()
            .map(|job| (job.uri.clone(), job.ticket))
            .collect();
        for job in batch {
            if last.get(&job.uri) != Some(&job.ticket) {
                continue;
            }
            let current = |latest: &Latest| {
                latest
                    .lock()
                    .map(|held| held.get(&job.uri) == Some(&job.ticket))
                    .unwrap_or(false)
            };
            if !current(latest) {
                continue;
            }
            let compiled = safely(|| transpile(&job.text));
            let found = compiled
                .as_ref()
                .and_then(|compiled| safely(|| diagnostics::from(&job.text, compiled)))
                .unwrap_or_default();
            // The underlines first: they are what a keystroke waits for.
            // Under the output's lock, so that a close cannot slip in
            // between the check and the write and be overwritten.
            if let Ok(mut out) = common.output.lock()
                && current(latest)
                && let Ok(mut published) = common.published.lock()
            {
                published.compiler.insert(job.uri.clone(), found);
                published.publish(&mut **out, &job.uri);
            }
            let shadow = compiled
                .and_then(Result::ok)
                .and_then(|out| safely(|| shadow::written(&job.uri, out)).flatten())
                .map(Arc::new);
            if let Some(shadow) = &shadow
                && let Ok(mut published) = common.published.lock()
            {
                published.pages.insert(
                    shadow.uri.clone(),
                    (
                        job.uri.clone(),
                        Arc::clone(shadow),
                        Arc::from(job.text.as_str()),
                    ),
                );
            }
            let _ = done.send(Done {
                uri: job.uri,
                ticket: job.ticket,
                shadow,
            });
        }
    }
}

/// A question for `rust-analyzer`, with everything it needs taken from
/// the reading loop at the moment it was asked.
struct Question {
    /// The id as the editor wrote it.
    id: String,
    method: String,
    body: String,
    uri: Option<String>,
    /// The page's text and version.
    text: Option<(String, i64)>,
    shadows: Shadows,
    server: Option<Arc<downstream::Server>>,
}

/// Answer the questions that go to `rust-analyzer`, one at a time, off
/// the thread that reads the editor.
///
/// A question waited for up to fifteen seconds on the reading thread
/// while `rust-analyzer` warmed up, and no keystroke was read meanwhile:
/// the underlines froze. Here it waits on its own, the editor goes on
/// being read, and a question the editor cancels stops waiting and is
/// cancelled downstream too.
fn questioning<W: Write>(questions: &mpsc::Receiver<Question>, common: &Common<W>) {
    while let Ok(question) = questions.recv() {
        let id = question.id.clone();
        let cancelled = {
            let cancelled = Arc::clone(&common.cancelled);
            let id = id.clone();
            move || {
                cancelled
                    .lock()
                    .map(|held| held.contains(&id))
                    .unwrap_or(false)
            }
        };
        // Given up on by the editor, or the window is closing: either
        // way nothing downstream is waited for any more.
        let abandoned = {
            let cancelled = cancelled.clone();
            let closing = Arc::clone(&common.closing);
            move || closing.load(Ordering::SeqCst) || cancelled()
        };
        let answer = if cancelled() {
            None
        } else {
            downstream::abandoning(abandoned, || safely(|| answered(&question)))
        };
        let said = match answer {
            // Cancelled, which the specification says is an error with
            // its own code: an editor drops it quietly.
            _ if cancelled() => format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32800,\
                 \"message\":\"cancelled\"}}}}"
            ),
            Some(answer) => {
                format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{answer}}}")
            }
            None => format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{}}}",
                empty_for(&question.method)
            ),
        };
        if let Ok(mut out) = common.output.lock() {
            rpc::write(&mut **out, &said);
        }
        if let Ok(mut queued) = common.queued.lock() {
            queued.remove(&id);
        }
        if let Ok(mut cancelled) = common.cancelled.lock() {
            cancelled.remove(&id);
        }
    }
}

/// The answer to one question, as the `result` to send.
fn answered(question: &Question) -> String {
    let method = question.method.as_str();
    let server = question.server.as_deref();
    match method {
        "textDocument/documentSymbol" | "textDocument/foldingRange" | "textDocument/inlayHint" => {
            about_the_file(method, &question.body, &question.shadows, server)
                .unwrap_or_else(|| "[]".to_string())
        }
        "completionItem/resolve" => {
            let item = json::object_field(&question.body, "params").unwrap_or("{}");
            let (untagged, tagged) = json::untag_item(item);
            resolved(&untagged, tagged.as_deref(), &question.shadows, server)
        }
        _ => {
            let mut documents = documents::Documents::new();
            if let (Some(uri), Some((text, version))) = (&question.uri, &question.text) {
                documents.opened(uri, text.clone(), *version);
            }
            let message = wire::parse(&question.body).unwrap_or(wire::Value::Null);
            let answer = assist(
                method,
                message.get("params"),
                &question.shadows,
                &documents,
                server,
            );
            // `completionItem/resolve` carries no document at all —
            // only whatever `data` the item already has — so the page
            // it came from has to travel on the item itself.
            match (&question.uri, method) {
                (Some(uri), "textDocument/completion") => {
                    safely(|| json::tag_items(&answer, uri)).unwrap_or(answer)
                }
                _ => answer,
            }
        }
    }
}

/// Put `rust-analyzer`'s diagnostics on the pages they are about.
///
/// It publishes them for the shadow, a file the developer never opens:
/// dropped, as they were, a type error showed nowhere until the next
/// `cargo build`. Each is moved back to the page through the position
/// map — and left out when it is about generated code, which has no
/// place in the page.
fn diagnosing<W: Write>(notices: &mpsc::Receiver<String>, common: &Common<W>) {
    loop {
        let notice = match notices.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(notice) => notice,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if common.finished.load(Ordering::SeqCst) {
                    return;
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        let Some(params) = json::object_field(&notice, "params") else {
            continue;
        };
        let Some(shadow_uri) = json::field(params, "uri") else {
            continue;
        };
        let Ok(mut out) = common.output.lock() else {
            return;
        };
        let Ok(mut published) = common.published.lock() else {
            return;
        };
        let Some((page, shadow, text)) = published.pages.get(&shadow_uri).cloned() else {
            continue;
        };
        let open = common
            .latest
            .lock()
            .map(|held| held.contains_key(&page))
            .unwrap_or(false);
        if !open {
            continue;
        }
        let listed = json::array_field(params, "diagnostics").unwrap_or("[]");
        let inside = &listed[1..listed.len().saturating_sub(1)];
        let mapped: Vec<String> = json::objects_in(inside)
            .into_iter()
            .filter_map(|(start, end)| {
                safely(|| diagnostics::mapped(&inside[start..end], &page, &shadow, &text)).flatten()
            })
            .collect();
        published.analyzer.insert(page.clone(), mapped);
        published.publish(&mut **out, &page);
    }
}

fn answer(input: &mut impl BufRead, output: &mut (impl Write + Send), downstream: Downstream) {
    let output = Mutex::new(output);
    let latest: Latest = Mutex::new(HashMap::new());
    let published = Mutex::new(Published::default());
    let common = Common {
        output: &output,
        latest: &latest,
        published: &published,
        queued: Arc::new(Mutex::new(HashSet::new())),
        cancelled: Arc::new(Mutex::new(HashSet::new())),
        closing: Arc::new(AtomicBool::new(false)),
        finished: AtomicBool::new(false),
    };
    let (jobs_to, jobs) = mpsc::channel::<Job>();
    let (done_to, done) = mpsc::channel::<Done>();
    let (questions_to, questions) = mpsc::channel::<Question>();
    let (notices_to, notices) = mpsc::channel::<String>();
    std::thread::scope(|scope| {
        let common = &common;
        scope.spawn(move || compiling(&jobs, &done_to, common));
        scope.spawn(move || questioning(&questions, common));
        scope.spawn(move || diagnosing(&notices, common));
        let mut session = Session {
            common,
            jobs: jobs_to,
            done,
            questions: questions_to,
            notices: notices_to,
            applied: HashMap::new(),
            ticket: 0,
            downstream,
            shadows: HashMap::new(),
        };
        session.read(input);
        // The queues close with the session, and the threads that read
        // them finish what they hold.
        drop(session);
        common.finished.store(true, Ordering::SeqCst);
    });
}

/// Everything the loop that reads the editor holds.
struct Session<'a, W: Write> {
    common: &'a Common<'a, W>,
    jobs: mpsc::Sender<Job>,
    done: mpsc::Receiver<Done>,
    questions: mpsc::Sender<Question>,
    /// Where `rust-analyzer` sends its diagnostics.
    notices: mpsc::Sender<String>,
    /// The ticket last applied per document.
    applied: HashMap<String, u64>,
    ticket: u64,
    downstream: Downstream,
    // The page each open document compiles to, by the document's URI.
    shadows: Shadows,
}

impl<W: Write> Session<'_, W> {
    /// Say something to the editor.
    fn say(&self, body: &str) {
        if let Ok(mut out) = self.common.output.lock() {
            rpc::write(&mut **out, body);
        }
    }

    /// Hand the document's current text to the compiler.
    fn submit(&mut self, uri: &str, documents: &documents::Documents) {
        let Some(text) = documents.text(uri) else {
            return;
        };
        self.ticket += 1;
        if let Ok(mut latest) = self.common.latest.lock() {
            latest.insert(uri.to_string(), self.ticket);
        }
        let _ = self.jobs.send(Job {
            uri: uri.to_string(),
            ticket: self.ticket,
            text: text.to_string(),
        });
    }

    /// Whether `uri` has a compile out that has not come back.
    fn pending(&self, uri: &str) -> bool {
        let latest = self
            .common
            .latest
            .lock()
            .ok()
            .and_then(|held| held.get(uri).copied());
        latest.is_some_and(|ticket| self.applied.get(uri).copied().unwrap_or(0) < ticket)
    }

    /// Take in every compile that has come back, without waiting.
    fn absorb(&mut self) {
        while let Ok(done) = self.done.try_recv() {
            self.apply(done);
        }
    }

    /// Wait until the shadow of `uri` — or of every document, for
    /// `None` — is the one for the text on screen. A question about the
    /// Rust of a page must not be answered from the text before the
    /// last keystroke.
    fn settle(&mut self, uri: Option<&str>) {
        self.absorb();
        loop {
            let waiting = match uri {
                Some(uri) => self.pending(uri),
                None => {
                    let uris: Vec<String> = self
                        .common
                        .latest
                        .lock()
                        .map(|held| held.keys().cloned().collect())
                        .unwrap_or_default();
                    uris.iter().any(|uri| self.pending(uri))
                }
            };
            if !waiting {
                return;
            }
            match self.done.recv() {
                Ok(done) => self.apply(done),
                Err(_) => return,
            }
        }
    }

    /// A compile that came back: its shadow goes downstream, if it is
    /// still the latest of a document still open.
    fn apply(&mut self, done: Done) {
        let current = self
            .common
            .latest
            .lock()
            .map(|held| held.get(&done.uri) == Some(&done.ticket))
            .unwrap_or(false);
        if !current {
            return;
        }
        self.applied.insert(done.uri.clone(), done.ticket);
        let Some(fresh) = done.shadow else {
            return;
        };
        let uri = done.uri;
        // The first page opened is what says which application is being
        // worked on, so it is where the server downstream starts.
        if let Some(page) = shadow::path_of(&uri) {
            self.downstream.ready_for(&page);
        }
        let telling = if self.shadows.contains_key(&uri) {
            "textDocument/didChange"
        } else {
            "textDocument/didOpen"
        };
        if let Some(server) = self.downstream.held(&self.shadows) {
            server.diagnostics_to(self.notices.clone());
            server.tell_real(telling, &shadow::told(&fresh, telling));
        }
        self.shadows.insert(uri, fresh);
    }

    /// A document closed: nothing of it is compiled or held any more.
    fn forget(&mut self, uri: &str, was_open: bool) {
        if let Ok(mut out) = self.common.output.lock() {
            if let Ok(mut latest) = self.common.latest.lock() {
                latest.remove(uri);
            }
            if let Ok(mut published) = self.common.published.lock() {
                published.forget(uri);
            }
            if was_open {
                rpc::write(&mut **out, &diagnostics::notification(uri, &[]));
            }
        }
        self.applied.remove(uri);
    }

    /// Hand a question to the thread that asks `rust-analyzer`, once the
    /// shadow of its page is the one for the text on screen.
    fn ask_later(
        &mut self,
        id: String,
        method: String,
        body: String,
        uri: Option<String>,
        documents: &documents::Documents,
    ) {
        if let Some(uri) = &uri {
            self.settle(Some(uri));
        }
        let server = self.downstream.held(&self.shadows);
        let shadows: Shadows = match &uri {
            Some(uri) => self
                .shadows
                .get(uri)
                .map(|shadow| (uri.clone(), Arc::clone(shadow)))
                .into_iter()
                .collect(),
            None => HashMap::new(),
        };
        let text = uri.as_deref().and_then(|uri| {
            Some((
                documents.text(uri)?.to_string(),
                documents.version(uri).unwrap_or(0),
            ))
        });
        if let Ok(mut queued) = self.common.queued.lock() {
            queued.insert(id.clone());
        }
        let _ = self.questions.send(Question {
            id,
            method,
            body,
            uri,
            text,
            shadows,
            server,
        });
    }

    fn read(&mut self, input: &mut impl BufRead) {
        // And the text itself, as the editor last sent it — the one thing in
        // this process that has to agree with the editor's window byte for
        // byte. The markup half of completion reads this rather than the
        // generated file: what is being completed is usually not valid Rust
        // yet, and that is the normal state of a file somebody is typing in.
        let mut documents = documents::Documents::new();
        // A document whose text has moved on but whose underlines have not
        // gone out yet, because more messages were already in the pipe. It
        // is flushed before this loop blocks on the pipe again, and before
        // any question that reads a shadow — so a burst of keystrokes costs
        // one compile instead of twenty, and nothing is ever left unsaid.
        let mut deferred: Option<String> = None;

        let mut frames = rpc::Frames::over(input);
        loop {
            self.absorb();
            if !frames.waiting()
                && let Some(uri) = deferred.take()
            {
                self.submit(&uri, &documents);
            }
            let Some(body) = frames.message() else {
                self.settle(None);
                return;
            };
            self.absorb();
            // Parsed, rather than searched for a quoted name. A `.rsx` is
            // allowed to contain the characters `"text":` and `"uri":`, and a
            // reader that took the document's own for the message's handed
            // the compiler a fragment of the page as the whole of it.
            let Some(message) = wire::parse(&body) else {
                continue;
            };
            let Some(method) = message.get("method").as_str().map(str::to_string) else {
                continue;
            };
            let params = message.get("params");
            let asked = message.get("id");
            // An id may be a number or, by the specification, a string, and
            // the answer must carry back the one that was sent: an editor
            // matches on it, and waits for ever on a question it cannot
            // match.
            let id = match asked {
                wire::Value::Text(text) => format!("\"{}\"", json::escape(text)),
                other => other.as_i64().unwrap_or(0).to_string(),
            };
            let uri_of_document = params
                .get("textDocument")
                .get("uri")
                .as_str()
                .map(str::to_string);

            // Whatever was deferred goes out unless this very message is the
            // next keystroke of the same burst. One rule, in one place: a
            // burst that ended in a `shutdown`, a question, a close, or
            // anything else at all used to lose its last change — and the
            // last change of a burst is the text on the developer's screen.
            let continues_the_burst = method == "textDocument/didChange"
                && deferred.is_some()
                && deferred.as_deref() == uri_of_document.as_deref();
            if !continues_the_burst && let Some(uri) = deferred.take() {
                self.submit(&uri, &documents);
            }

            match method.as_str() {
                "initialize" => {
                    // What the editor can do goes to `rust-analyzer` when it
                    // starts, filtered to what this server carries back.
                    if let Downstream::Start(_, capabilities) = &mut self.downstream {
                        let editor = json::object_field(&body, "params")
                            .and_then(|params| json::object_field(params, "capabilities"))
                            .unwrap_or("{}");
                        *capabilities = downstream::capabilities_for(editor);
                    }
                    // What is promised is what there is: an editor told a
                    // server provides completion asks it, and waits. The
                    // server itself starts at the first page opened, which
                    // is the first moment anything says which application
                    // is being worked on.
                    // Completion is promised whatever else is installed: the
                    // tags, the attributes, the components and the style
                    // keys are the server's own, and they need no
                    // `rust-analyzer`, no built project and no compile at
                    // all. An editor that was not told so would never ask.
                    //
                    // The trigger characters are where a developer is when
                    // they want a list: `<` opens a tag, a space starts an
                    // attribute, `/` closes a tag, and `{`, `.` and `:` are
                    // inside an expression.
                    let completion = ",\"completionProvider\":{\"triggerCharacters\":\
                                  [\"<\",\" \",\"/\",\"{\",\".\",\":\"]}";
                    // `resolveProvider` only when there is a server behind
                    // this one to resolve with: a developer with no
                    // `rust-analyzer` must never be promised an import
                    // edit nobody will ever supply.
                    let completion_with_resolve = ",\"completionProvider\":{\"triggerCharacters\":\
                                  [\"<\",\" \",\"/\",\"{\",\".\",\":\"],\
                                  \"resolveProvider\":true}";
                    // Everything else `rust-analyzer` answers, promised
                    // only when there is a `rust-analyzer` to answer it.
                    //
                    // They are all the same round trip as `definition`,
                    // and they are correct for one reason worth writing
                    // down: a generated page keeps its own line numbers.
                    // `every_page_keeps_its_line_count` is a law of the
                    // compiler, so line *N* of the shadow is line *N* of
                    // the `.rsx`, and a range that comes back needs no
                    // translation at all. Columns are the only thing that
                    // moves, and only on the lines the rewrite rebuilt.
                    //
                    // Not here, and each for a reason:
                    // `rename` and `codeAction`, because both hand back
                    // edits with columns in them and a column that is
                    // wrong by two characters rewrites the wrong part of
                    // somebody's file; and `formatting`, because the text
                    // being formatted is generated Rust and the answer
                    // would be a `.rsx` reformatted as Rust.
                    let more = "\"hoverProvider\":true,\"definitionProvider\":true,\
                            \"typeDefinitionProvider\":true,\"implementationProvider\":true,\
                            \"referencesProvider\":true,\"documentHighlightProvider\":true,\
                            \"documentSymbolProvider\":true,\"foldingRangeProvider\":true,\
                            \"inlayHintProvider\":true,\
                            \"signatureHelpProvider\":{\"triggerCharacters\":[\"(\",\",\"]}";
                    let assistance = if self.downstream.exists() {
                        format!("{completion_with_resolve},{more}")
                    } else {
                        completion.to_string()
                    };
                    self.say(
                    &format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"capabilities\":{{\
                         \"textDocumentSync\":1{assistance}}},\"serverInfo\":{{\"name\":\"rustx-lsp\",\
                         \"version\":\"{}\"}}}}}}",
                        env!("CARGO_PKG_VERSION")
                    ),
                );
                }
                // The three a developer asks for with the keyboard. Each one
                // is the same three steps: the position becomes a position in
                // the shadow, the question goes downstream, and what comes
                // back is told where it really is.
                // Whole-file questions: no position in them, so the
                // shadow answers directly. `rust-analyzer` already holds
                // the shadow's current text -- every question that swaps it
                // puts it back -- so nothing has to be handed over first.
                "textDocument/documentSymbol"
                | "textDocument/foldingRange"
                | "textDocument/inlayHint" => {
                    self.ask_later(
                        id,
                        method.clone(),
                        body.clone(),
                        uri_of_document,
                        &documents,
                    );
                }
                "textDocument/completion"
                | "textDocument/hover"
                | "textDocument/definition"
                | "textDocument/typeDefinition"
                | "textDocument/implementation"
                | "textDocument/references"
                | "textDocument/documentHighlight"
                | "textDocument/signatureHelp" => {
                    // The markup first: it needs nothing but the text, so
                    // it answers while `rust-analyzer` is still loading, and
                    // it answers for positions that have no counterpart in
                    // the generated file at all.
                    match safely(|| offer(&method, params, &documents)).flatten() {
                        Some(items) => {
                            // `completionItem/resolve` carries no document
                            // at all — only whatever `data` the item
                            // already has — so the page it came from has to
                            // travel on the item itself.
                            let answer = match &uri_of_document {
                                Some(uri) => safely(|| json::tag_items(&items, uri))
                                    .unwrap_or_else(|| items.clone()),
                                None => items,
                            };
                            self.say(&format!(
                                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{answer}}}"
                            ));
                        }
                        None => self.ask_later(
                            id,
                            method.clone(),
                            body.clone(),
                            uri_of_document,
                            &documents,
                        ),
                    }
                }
                // The whole text arrives on open, and on every change too
                // unless a client has decided otherwise: `textDocumentSync:
                // 1` is what this server asks for, because a compiler reads
                // a file from its first byte. A client that sends ranges
                // anyway is applied correctly rather than misread.
                "textDocument/didOpen" => {
                    let (Some(uri), Some(text)) = (
                        uri_of_document,
                        params.get("textDocument").get("text").as_str(),
                    ) else {
                        continue;
                    };
                    let version = params
                        .get("textDocument")
                        .get("version")
                        .as_i64()
                        .unwrap_or(0);
                    documents.opened(&uri, text.to_string(), version);
                    self.submit(&uri, &documents);
                }
                "textDocument/didChange" => {
                    let Some(uri) = uri_of_document else {
                        continue;
                    };
                    let version = params.get("textDocument").get("version").as_i64();
                    let changes = documents::changes_in(params);
                    if documents.changed(&uri, version, &changes) == documents::Applied::Ignored {
                        continue;
                    }
                    // Somebody typing quickly puts several notifications in
                    // the pipe before the first has been answered, and every
                    // one but the last describes a text that is no longer on
                    // screen. The change itself is always applied; only the
                    // compiling waits for the end of the burst.
                    if frames.waiting() {
                        deferred = Some(uri);
                    } else {
                        self.submit(&uri, &documents);
                    }
                }
                // The editor has closed the file. Everything held for it goes
                // — and its underlines are withdrawn, because an editor keeps
                // showing what a server published until the server says
                // there is nothing, and a closed file that still has a red
                // squiggle in the problems panel is a lie that survives
                // until the window is reloaded.
                "textDocument/didClose" => {
                    let Some(uri) = uri_of_document else {
                        continue;
                    };
                    // What was being compiled for it goes out first, so the
                    // withdrawal is the last word about the file.
                    self.settle(Some(&uri));
                    let was_open = documents.closed(&uri);
                    let shadow = self.shadows.remove(&uri);
                    self.forget(&uri, was_open);
                    // And the downstream server is told too, or it keeps a
                    // text nobody has open and answers about it.
                    if let Some(shadow) = shadow
                        && let Some(server) = self.downstream.held(&self.shadows)
                    {
                        server.tell(
                            "textDocument/didClose",
                            &format!(
                                "{{\"textDocument\":{{\"uri\":\"{}\"}}}}",
                                json::escape(&shadow.uri)
                            ),
                        );
                    }
                }
                // The item is `params` itself, with no envelope and no
                // document attached to the question — the tag this server
                // wrote onto it (Task 2) is the only way back to a shadow.
                "completionItem/resolve" => {
                    // Forwarded as it was written, which is why this one is
                    // read out of the raw body: an item carries `data` that
                    // belongs to `rust-analyzer`, and it has to go back
                    // exactly as it came.
                    let item = json::object_field(&body, "params").unwrap_or("{}");
                    let (_, tagged) = json::untag_item(item);
                    self.ask_later(id, method.clone(), body.clone(), tagged, &documents);
                }
                // The editor no longer wants an answer. One still in the
                // queue is answered at once as cancelled; one being asked
                // stops waiting and is cancelled downstream.
                "$/cancelRequest" => {
                    let cancelled = match params.get("id") {
                        wire::Value::Text(text) => format!("\"{}\"", json::escape(text)),
                        other => other.as_i64().unwrap_or(0).to_string(),
                    };
                    let queued = self
                        .common
                        .queued
                        .lock()
                        .map(|held| held.contains(&cancelled))
                        .unwrap_or(false);
                    if queued && let Ok(mut held) = self.common.cancelled.lock() {
                        held.insert(cancelled);
                    }
                }
                "shutdown" => {
                    // Whatever is still compiling goes out first.
                    self.settle(None);
                    self.say(&format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":null}}"
                    ));
                }
                // The editor is closing this window. Anything after it is
                // not ours to answer.
                "exit" => {
                    self.common.closing.store(true, Ordering::SeqCst);
                    self.settle(None);
                    return;
                }
                // Something this server does not do. A notification is
                // ignored, which is what the specification asks for; a
                // *request* is refused, because a request with no answer is
                // an editor waiting on a spinner until it times out.
                _ => {
                    if !asked.is_null() {
                        self.say(&format!(
                            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32601,\
                             \"message\":\"rustx-lsp does not answer {}\"}}}}",
                            json::escape(&method)
                        ));
                    }
                }
            }
        }
    }
}

/// What an answer is when there is nothing to say: `null` for a hover,
/// an empty list for anything else.
///
/// Never an error. An editor told a question failed shows the developer
/// a dialog, and "there is nothing to say about the inside of a tag" is
/// not a failure.
fn empty_for(method: &str) -> &'static str {
    // A client reads `null` and `[]` differently, and handing back the
    // wrong empty is how a popup gets stuck on screen: VS Code keeps
    // the last signature help it was shown until it is told `null`,
    // and reads `[]` as "an answer with no items in it".
    if method.ends_with("hover") || method.ends_with("signatureHelp") {
        "null"
    } else {
        "[]"
    }
}

/// Ask `rust-analyzer` a question about the whole file.
///
/// `documentSymbol`, `foldingRange` and `inlayHint` carry no position
/// -- the first two carry nothing but a document and the third a range
/// -- so the question goes over with the shadow's URI in place of the
/// page's, and what comes back needs only the URI put back. The lines
/// are already the page's own: see the note in `initialize`.
fn about_the_file(
    method: &str,
    body: &str,
    shadows: &Shadows,
    downstream: Option<&downstream::Server>,
) -> Option<String> {
    let params = json::object_field(body, "params")?;
    let server = downstream?;
    // The URI as the client wrote it, taken from the text rather than
    // parsed, so that what goes downstream is the client's own
    // parameters with one string changed.
    let uri = {
        let value = wire::parse(params)?;
        value.get("textDocument").get("uri").as_str()?.to_string()
    };
    let shadow = shadows.get(&uri)?;
    let asked = params.replace(&json::escape(&uri), &json::escape(&shadow.uri));
    let answer = server.ask(method, &asked)?;
    let result = cut_result(&answer)?;
    if result == "null" {
        return None;
    }
    Some(shadow::retargeted(result, &uri, shadow))
}

/// What the server offers out of its own head, or nothing when the
/// position is not in the markup.
///
/// `None` means "not mine": the caller then asks `rust-analyzer`
/// through the position map, which is the right answer for a position in
/// the developer's own Rust.
fn offer(method: &str, params: &wire::Value, documents: &documents::Documents) -> Option<String> {
    // A hover or a definition on a tag name has nothing to say that the
    // tag itself does not: the markup half answers completion only.
    if method != "textDocument/completion" {
        return None;
    }
    let uri = params.get("textDocument").get("uri").as_str()?;
    let source = documents.text(uri)?;
    let asked = documents::position_in(params.get("position"))?;
    // LSP counts from zero and in UTF-16 units; everything inside this
    // server counts from one and in characters, because that is how a
    // developer and a compiler count. An emoji earlier on the line is
    // two units and one character, and a position that was not
    // converted landed in the wrong word.
    let line = asked.line + 1;
    let character = documents::character_in(source, asked.line, asked.character) + 1;

    let page = match shadow::path_of(uri) {
        Some(path) => suggest::page_of(source, &path),
        None => suggest::Page {
            components: rustx_compiler::promote::component_signatures(source),
            libraries: Vec::new(),
            application: None,
        },
    };

    let items = match inside::at(source, line, character) {
        inside::Place::Rust => return None,
        inside::Place::TagName { typed } => suggest::tags(&typed, &page),
        inside::Place::ClosingTag { open } => suggest::closing(&open),
        inside::Place::AttributeName {
            tag,
            typed,
            already,
        } => suggest::attributes(&tag, &typed, &page, &already),
        inside::Place::StyleKey { typed } => suggest::style_keys(&typed),
        // In an attribute's value, or in the text between two tags:
        // nothing the server knows, and a list of tags in the middle of
        // a sentence would be worse than nothing.
        inside::Place::AttributeValue { .. } => Vec::new(),
        // The expression's own completions come from `rust-analyzer`.
        inside::Place::Expression { .. } => return None,
    };
    Some(suggest::list(&items))
}

/// Ask the downstream server what the editor asked us, about the shadow
/// instead of the page, and say where the answer really is.
///
/// Every refusal is an empty answer rather than an error: an editor that
/// is told a question failed shows the developer a dialog, and "there is
/// nothing to say about the inside of a tag" is not a failure.
fn assist(
    method: &str,
    params: &wire::Value,
    shadows: &Shadows,
    documents: &documents::Documents,
    downstream: Option<&downstream::Server>,
) -> String {
    let empty = empty_for(method);
    let (Some(server), Some(uri)) = (downstream, params.get("textDocument").get("uri").as_str())
    else {
        return empty.to_string();
    };
    let Some(shadow) = shadows.get(uri) else {
        return empty.to_string();
    };
    let Some(asked) = documents::position_in(params.get("position")) else {
        return empty.to_string();
    };

    // LSP counts lines from zero and characters in UTF-16 units; the map
    // counts lines from one and characters in characters, because that
    // is how a developer and a compiler count.
    let source = documents.text(uri).unwrap_or("");
    let asked_line = asked.line + 1;
    let asked_character = documents::character_in(source, asked.line, asked.character) + 1;

    // A position inside a `{…}` has no column in the generated file,
    // because a whole region is emitted on one line. So the file is
    // rebuilt for this one question, with the expression at its own
    // line and column — and then the position needs no translation at
    // all.
    // The Rust between braces is copied as written, and the map knows
    // where each run of it went: that answer needs no rebuilt file.
    let on_a_run = shadow.map.segments().iter().any(|s| {
        s.rsx.0 == asked_line && asked_character >= s.rsx.1 && asked_character <= s.rsx.1 + s.length
    });
    let picked = if on_a_run {
        None
    } else {
        picked::file(source, &shadow.rust, asked_line, asked_character)
    };
    if let Some(made) = picked {
        let answered = ask_about(server, method, shadow, &made, asked_line, asked_character);
        return shadow::back(
            &answered.unwrap_or_else(|| empty.to_string()),
            uri,
            shadow,
            source,
        );
    }

    let (line, character) = match shadow
        .map
        .to_generated_position(asked_line, asked_character)
    {
        Some(position) => position,
        // On a line the rewrite rebuilt. The map calls it opaque, and a
        // question with no position used to be answered with nothing --
        // which is every line that reads a value, every handler, every
        // `async` block: precisely the lines where somebody reaches for
        // a crate's name, and what made it look as though the whole
        // path had to be typed before anything was offered. Most of
        // such a line is still the developer's own text, so the column
        // is found by matching what is in front of the cursor.
        None => {
            let page_line = source.lines().nth(asked_line - 1).unwrap_or("");
            let generated_line = shadow.rust.lines().nth(asked_line - 1).unwrap_or("");
            let Some(column) = picked::aligned(page_line, generated_line, asked_character) else {
                // Nothing of the line survived the rewrite: a position
                // next door is not an answer, it is a wrong one.
                return empty.to_string();
            };
            let asked = format!(
                "{{\"textDocument\":{{\"uri\":\"{}\"}},\"position\":{{\"line\":{},\"character\":{}}}}}",
                json::escape(&shadow.uri),
                asked_line - 1,
                column - 1
            );
            let Some(answer) = server.ask(method, &asked) else {
                return empty.to_string();
            };
            let result = cut_result(&answer).unwrap_or(empty);
            // Back by the distance it went out, so a `textEdit` lands
            // on what was typed and not on what the rewrite put there.
            let by = asked_character as isize - column as isize;
            return picked::shifted(
                &shadow::back(result, uri, shadow, source),
                asked_line - 1,
                by,
            );
        }
    };

    let asked = format!(
        "{{\"textDocument\":{{\"uri\":\"{}\"}},\"position\":{{\"line\":{},\"character\":{}}}}}",
        json::escape(&shadow.uri),
        line - 1,
        character - 1
    );
    let mut answer = server.ask(method, &asked);
    // `null` from a server still loading: once more with patience, as
    // `ask_about` does.
    if answer.as_deref().and_then(cut_result).unwrap_or("null") == "null" {
        answer = server.ask_again(method, &asked).or(answer);
    }
    let Some(answer) = answer else {
        return empty.to_string();
    };

    // What came back is about the shadow; the editor is holding the
    // page. The two files have the same lines — a region puts back the
    // newlines its expression swallowed — so naming the page is the
    // whole translation, except on a run of braced Rust, whose columns
    // (and, in a region, line) are the map's to give back. Only for an
    // answer that names no file: a definition's lines are another file's.
    let result = cut_result(&answer).unwrap_or(empty);
    let back = shadow::back(result, uri, shadow, source);
    if on_a_run
        && matches!(
            method,
            "textDocument/hover" | "textDocument/completion" | "textDocument/signatureHelp"
        )
    {
        return picked::remapped(&back, line - 1, |l, c| shadow.map.to_rsx_position(l, c));
    }
    back
}

/// Ask `server` about `made` — a file built for this question — and put
/// the real one back afterwards, whatever happened.
///
/// The downstream server holds one text per file; leaving the made one
/// in place would mean the next underlining, the next hover and the next
/// change were all computed against a file nobody wrote.
fn ask_about(
    server: &downstream::Server,
    method: &str,
    shadow: &shadow::Shadow,
    made: &str,
    line: usize,
    character: usize,
) -> Option<String> {
    server.tell(
        "textDocument/didChange",
        &shadow::changed(&shadow.uri, made),
    );
    let asked = format!(
        "{{\"textDocument\":{{\"uri\":\"{}\"}},\"position\":{{\"line\":{},\"character\":{}}}}}",
        json::escape(&shadow.uri),
        line - 1,
        character - 1
    );
    // Once, quickly; and if that said nothing, once more with patience.
    // `rust-analyzer` answers `null` to a question about a file it has
    // only just been handed, and the file built for this question is
    // always one of those. Without the second attempt the first list a
    // developer asks for in a session is empty, every session.
    let mut answer = server.ask(method, &asked);
    if answer.as_deref().and_then(cut_result).unwrap_or("null") == "null" {
        answer = server.ask_again(method, &asked);
    }
    // Back to the real file before anything else is asked.
    server.tell_real(
        "textDocument/didChange",
        &shadow::changed(&shadow.uri, &shadow.rust),
    );
    cut_result(answer.as_deref()?).map(str::to_string)
}

/// Answer `completionItem/resolve` about `item`, already untagged.
///
/// Unchanged whenever there is nowhere to ask: no tag at all (the
/// markup's own items, or an item a client resolves twice), no shadow
/// for the tagged URI, or no live server to ask.
fn resolved(
    item: &str,
    uri: Option<&str>,
    shadows: &Shadows,
    downstream: Option<&downstream::Server>,
) -> String {
    let (Some(uri), Some(server)) = (uri, downstream) else {
        return item.to_string();
    };
    let Some(shadow) = shadows.get(uri) else {
        return item.to_string();
    };
    let Some(answer) = server.ask("completionItem/resolve", item) else {
        return item.to_string();
    };
    let result = cut_result(&answer).unwrap_or(item);
    retarget_edits(result, &shadow.map)
}

/// Every `additionalTextEdits` entry of a resolved item, each range
/// translated from the shadow's coordinates to the `.rsx`'s. An edit
/// whose start or end has no equivalent there is dropped outright: a
/// wrong position is worse than a missing one (Review Focus 1 of the
/// plan this answers).
fn retarget_edits(item: &str, map: &rustx_compiler::map::PositionMap) -> String {
    let Some(edits) = json::array_field(item, "additionalTextEdits") else {
        return item.to_string();
    };
    let inside = &edits[1..edits.len().saturating_sub(1)];
    let kept: Vec<String> = json::objects_in(inside)
        .into_iter()
        .filter_map(|(start, end)| retargeted_edit(&inside[start..end], map))
        .collect();
    let rebuilt = format!("[{}]", kept.join(","));
    json::replace_field(item, "additionalTextEdits", '[', ']', &rebuilt)
}

/// One `additionalTextEdits` entry, its range translated — `None` when
/// either end has no `.rsx` equivalent at all.
fn retargeted_edit(edit: &str, map: &rustx_compiler::map::PositionMap) -> Option<String> {
    let range = json::object_field(edit, "range")?;
    let start = json::object_field(range, "start")?;
    let end = json::object_field(range, "end")?;
    let (start_line, start_character) = (
        json::number(start, "line")?,
        json::number(start, "character")?,
    );
    let (end_line, end_character) = (json::number(end, "line")?, json::number(end, "character")?);
    // LSP counts lines and characters from zero; the map, like a
    // developer, counts both from one.
    let (rsx_start_line, rsx_start_character) =
        map.to_rsx_position(start_line as usize + 1, start_character as usize + 1)?;
    let (rsx_end_line, rsx_end_character) =
        map.to_rsx_position(end_line as usize + 1, end_character as usize + 1)?;
    let new_text = json::field(edit, "newText").unwrap_or_default();
    Some(format!(
        "{{\"range\":{{\"start\":{{\"line\":{},\"character\":{}}},\"end\":{{\"line\":{},\
         \"character\":{}}}}},\"newText\":\"{}\"}}",
        rsx_start_line - 1,
        rsx_start_character - 1,
        rsx_end_line - 1,
        rsx_end_character - 1,
        json::escape(&new_text),
    ))
}

/// The `result` of an answer, as text, braces and brackets balanced.
///
/// Hand-written, like everything else that reads JSON here: what is
/// needed is one value out of one envelope, and the envelope is this
/// server's own.
fn cut_result(answer: &str) -> Option<&str> {
    let at = answer.find("\"result\"")?;
    let rest = answer[at + "\"result\"".len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let opening = rest.chars().next()?;
    let closing = match opening {
        '{' => '}',
        '[' => ']',
        // `null`, a number, a string: it ends where the envelope does.
        _ => {
            let end = rest.rfind('}')?;
            return Some(rest[..end].trim_end().trim_end_matches(','));
        }
    };

    let mut depth = 0_usize;
    let mut inside_text = false;
    let mut escaped = false;
    for (at, letter) in rest.char_indices() {
        if inside_text {
            match letter {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => inside_text = false,
                _ => {}
            }
            continue;
        }
        match letter {
            '"' => inside_text = true,
            letter if letter == opening => depth += 1,
            letter if letter == closing => {
                // Below zero would be a panic in a debug build and a
                // wrapped count in a release one; neither is an answer.
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(&rest[..=at]);
                }
            }
            _ => {}
        }
    }
    None
}

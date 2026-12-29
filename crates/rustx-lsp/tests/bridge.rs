//! The bridge to `rust-analyzer`, with a slow or chatty one behind it.
//!
//! A question waited on the thread that reads the editor, so a slow
//! answer froze the underlines; and `rust-analyzer`'s own diagnostics
//! were dropped. Both are tested here with a downstream server made of
//! two streams.

use std::io::{BufReader, Cursor, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustx_lsp::downstream::Server;
use rustx_lsp::{json, serve_with};

fn framed(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// An output that notes when each message went out.
#[derive(Clone, Default)]
struct Timed {
    log: Arc<Mutex<Vec<(Instant, String)>>>,
}

impl Write for Timed {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.log
            .lock()
            .unwrap()
            .push((Instant::now(), String::from_utf8_lossy(bytes).to_string()));
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A downstream server that says nothing for ten seconds.
struct Silent;

impl Read for Silent {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        std::thread::sleep(Duration::from_secs(10));
        Ok(0)
    }
}

fn an_application(page: &str) -> (std::path::PathBuf, String) {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "rustx-bridge-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    std::fs::create_dir_all(root.join("app")).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"bridged\"\n").unwrap();
    let page_path = root.join("app/page.rsx");
    std::fs::write(&page_path, page).unwrap();
    (root, rustx_lsp::shadow::uri_of(&page_path))
}

fn opened(uri: &str, text: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"rsx","version":1,"text":"{}"}}}}}}"#,
        json::escape(uri),
        json::escape(text)
    )
}

const PAGE: &str =
    "fn Page() -> Element {\n    let x: u32 = \"a\";\n    return <p>bonjour</p>;\n}\n";

#[test]
fn a_slow_answer_does_not_hold_up_the_underlines_and_a_cancel_stops_it() {
    let (root, uri) = an_application(PAGE);
    let told = Timed::default();
    let downstream = Server::over(Box::new(BufReader::new(Silent)), Box::new(told.clone()));

    let broken = PAGE.replace("<p>bonjour</p>", "<p>bonjour</dvi>");
    let stream: String = [
        opened(&uri, PAGE),
        // On `x`: Rust, so `rust-analyzer` is asked, and says nothing.
        format!(
            r#"{{"jsonrpc":"2.0","id":7,"method":"textDocument/hover","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":1,"character":8}}}}}}"#,
            json::escape(&uri)
        ),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{}","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            json::escape(&uri),
            json::escape(&broken)
        ),
        r#"{"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":7}}"#.to_string(),
    ]
    .iter()
    .map(|body| framed(body))
    .collect();

    let output = Timed::default();
    let started = Instant::now();
    serve_with(
        &mut Cursor::new(stream.into_bytes()),
        &mut output.clone(),
        Some(downstream),
    );

    let log = output.log.lock().unwrap();
    let (published, _) = log
        .iter()
        .find(|(_, said)| said.contains("publishDiagnostics") && said.contains("dvi"))
        .expect("the change was published");
    let (answered, answer) = log
        .iter()
        .find(|(_, said)| json::number(said, "id") == Some(7))
        .expect("the hover was answered");
    let publishing = published.duration_since(started);
    let answering = answered.duration_since(started);
    println!("change published after {publishing:?}, cancelled hover answered after {answering:?}");
    assert!(
        publishing < Duration::from_millis(1000),
        "the change waited {publishing:?} behind a question"
    );
    assert!(answer.contains("-32800"), "got {answer}");
    assert!(
        answering < Duration::from_millis(2000),
        "the cancelled question waited {answering:?}"
    );
    let downstream_heard: String = told
        .log
        .lock()
        .unwrap()
        .iter()
        .map(|(_, said)| said.clone())
        .collect();
    // A question cancelled before it was asked is never asked; one that
    // was asked is cancelled downstream too.
    let asked = downstream_heard
        .matches("\"method\":\"textDocument/hover\"")
        .count();
    assert!(asked <= 1, "asked again after a cancel: {downstream_heard}");
    let cancelled = downstream_heard.matches("$/cancelRequest").count();
    assert_eq!(
        asked, cancelled,
        "rust-analyzer was not told: {downstream_heard}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rust_analyzers_diagnostics_are_put_on_the_page() {
    let (root, uri) = an_application(PAGE);
    let shadow = rustx_lsp::shadow::uri_of(
        &rustx_lsp::crate_for_pages::directory_for(&root).join("page.rs"),
    );
    // One about the page's own Rust, line 2; one about the line the
    // shadow adds at its end, which the page does not have.
    let notice = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{}","diagnostics":[{{"range":{{"start":{{"line":1,"character":17}},"end":{{"line":1,"character":20}}}},"severity":1,"source":"rust-analyzer","message":"mismatched types"}},{{"range":{{"start":{{"line":5,"character":0}},"end":{{"line":5,"character":3}}}},"severity":2,"message":"unused import"}}]}}}}"#,
        json::escape(&shadow)
    );
    let downstream = Server::over(
        Box::new(Cursor::new(framed(&notice).into_bytes())),
        Box::new(Vec::new()),
    );
    let stream = framed(&opened(&uri, PAGE));
    let output = Timed::default();
    serve_with(
        &mut Cursor::new(stream.into_bytes()),
        &mut output.clone(),
        Some(downstream),
    );

    let log = output.log.lock().unwrap();
    let last = log
        .iter()
        .rev()
        .find(|(_, said)| said.contains("publishDiagnostics"))
        .map(|(_, said)| said.clone())
        .expect("something was published");
    assert!(last.contains(&json::escape(&uri)), "about the page: {last}");
    assert!(last.contains("mismatched types"), "got {last}");
    assert!(
        last.contains(r#""start":{"line":1,"character":17}"#),
        "on the page's own column: {last}"
    );
    assert!(!last.contains("unused import"), "generated code: {last}");
    assert!(!last.contains("rustx-editor"), "{last}");
    let _ = std::fs::remove_dir_all(&root);
}

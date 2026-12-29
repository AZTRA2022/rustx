//! How long the server keeps an editor waiting, on a real page.
//!
//! Ignored by default: it compiles `apps/remote-files/app/page.rsx`, the
//! largest page in the repository, which takes seconds in a debug build.
//! Run with `cargo test -p rustx-lsp --test timing -- --ignored --nocapture`.

use std::io::{Cursor, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustx_lsp::{json, serve_with};

/// An output that notes when each message went out.
#[derive(Clone)]
struct Timed {
    start: Instant,
    log: Arc<Mutex<Vec<(Duration, String)>>>,
}

impl Write for Timed {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(bytes).to_string();
        self.log.lock().unwrap().push((self.start.elapsed(), text));
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn framed(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

#[test]
#[ignore]
fn remote_files_open_and_change() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let original = here.join("../../apps/remote-files/app/page.rsx");
    let text = std::fs::read_to_string(&original).expect("the page");
    // A copy of the application's shape, so nothing is written into the
    // real one.
    let root = std::env::temp_dir().join(format!("rustx-timing-{}", std::process::id()));
    std::fs::create_dir_all(root.join("app")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"timing\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(root.join("app/page.rsx"), &text).unwrap();
    let uri = rustx_lsp::shadow::uri_of(&root.join("app/page.rsx"));

    let changed = format!("{text}\n");
    let stream = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"rsx","version":1,"text":"{}"}}}}}}"#,
            json::escape(&uri),
            json::escape(&text)
        ),
        // A question about the markup, asked while the page compiles.
        format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":257,"character":10}}}}}}"#,
            json::escape(&uri)
        ),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{}","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            json::escape(&uri),
            json::escape(&changed)
        ),
        r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#.to_string(),
    ]
    .iter()
    .map(|body| framed(body))
    .collect::<String>();

    let mut output = Timed {
        start: Instant::now(),
        log: Arc::new(Mutex::new(Vec::new())),
    };
    let start = Instant::now();
    serve_with(&mut Cursor::new(stream.into_bytes()), &mut output, None);
    let total = start.elapsed();

    for (at, said) in output.log.lock().unwrap().iter() {
        let what = if said.contains("publishDiagnostics") {
            "publishDiagnostics".to_string()
        } else if let Some(id) = json::number(said, "id") {
            format!("answer #{id}")
        } else {
            continue;
        };
        println!("{:>8.0} ms  {what}", at.as_secs_f64() * 1000.0);
    }
    println!("{:>8.0} ms  total", total.as_secs_f64() * 1000.0);
    let _ = std::fs::remove_dir_all(&root);
}

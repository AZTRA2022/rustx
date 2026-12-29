//! One change, one compile.
//!
//! The underlines and the shadow both come from compiling the page, and
//! a page compiled twice per keystroke is a server twice as slow as it
//! has to be: seconds, on a large page in a debug build. Counted through
//! `rustx_lsp::compiles`, in a test binary of its own so that no other
//! test compiles anything meanwhile.

use std::io::Cursor;

use rustx_lsp::{json, serve_with};

fn framed(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

#[test]
fn each_change_is_compiled_once_and_still_publishes_and_shadows() {
    let root = std::env::temp_dir().join(format!("rustx-compiles-{}", std::process::id()));
    std::fs::create_dir_all(root.join("app")).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"counted\"\n").unwrap();
    let page = root.join("app/page.rsx");
    let text = "fn Page() -> Element {\n    return <p>bonjour</p>;\n}\n";
    std::fs::write(&page, text).unwrap();
    let uri = rustx_lsp::shadow::uri_of(&page);

    let stream: String = [
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"rsx","version":1,"text":"{}"}}}}}}"#,
            json::escape(&uri),
            json::escape(text)
        ),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{}","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            json::escape(&uri),
            json::escape(&text.replace("bonjour", "bonsoir"))
        ),
        r#"{"jsonrpc":"2.0","id":9,"method":"shutdown"}"#.to_string(),
    ]
    .iter()
    .map(|body| framed(body))
    .collect();

    // Where the shadow goes, learnt by writing the first text there; the
    // server must leave the last one.
    let shadow = rustx_lsp::shadow::of(&uri, text).expect("a shadow").path;
    let before = rustx_lsp::compiles();
    let mut output = Vec::new();
    serve_with(&mut Cursor::new(stream.into_bytes()), &mut output, None);
    let said = String::from_utf8(output).unwrap();

    // The change may be folded into the open when both are already in
    // the pipe, so one or two compiles, never more than one per message.
    let compiled = rustx_lsp::compiles() - before;
    assert!(
        (1..=2).contains(&compiled),
        "{compiled} compiles for an open and one change"
    );
    assert!(said.contains("publishDiagnostics"), "got {said}");
    let written = std::fs::read_to_string(shadow).unwrap();
    assert!(written.contains("bonsoir"), "got {written}");
    let _ = std::fs::remove_dir_all(&root);
}

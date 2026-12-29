//! Talking to a language server of our own.
//!
//! What `rustx-lsp` cannot answer — completion, hovers, definitions —
//! it asks `rust-analyzer`. That makes it a client as well as a server,
//! and a client's failures are its own: an answer that belongs to
//! another question, a notification arriving in the middle of one, a
//! child that is not installed, a child that died an hour ago.
//!
//! None of it needs `rust-analyzer` to be tested: a server is two
//! streams, so the tests hand it two.

use std::io::Cursor;
use std::time::{Duration, Instant};

use rustx_lsp::downstream::Server;

fn framed(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// Un enfant qui imprime un fichier puis sort.
///
/// `cmd /c type` sur Windows, `cat` ailleurs. Ce que les tests veulent
/// est un processus qui parle et s'arrete, pas un interpreteur en
/// particulier -- et `cmd` n'existe pas sur les deux autres
/// plateformes, ou ces tests echouaient a demarrer quoi que ce soit.
fn printing(path: &str) -> Option<Server> {
    if cfg!(windows) {
        Server::start_with("cmd", &["/c", "type", path])
    } else {
        Server::start_with("cat", &[path])
    }
}

/// A server whose answers are written in advance.
fn canned(messages: &[&str]) -> Server {
    let stream: String = messages.iter().map(|body| framed(body)).collect();
    Server::over(
        Box::new(Cursor::new(stream.into_bytes())),
        Box::new(Vec::new()),
    )
}

#[test]
fn a_question_finds_its_own_answer_among_notifications() {
    // An editor's server talks while it works: progress, logs, the
    // diagnostics of its own. A client that takes the first message for
    // its answer shows a log line as a hover.
    let server = canned(&[
        "{\"jsonrpc\":\"2.0\",\"method\":\"window/logMessage\",\"params\":{\"message\":\"indexing\"}}",
        "{\"jsonrpc\":\"2.0\",\"method\":\"$/progress\",\"params\":{}}",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"contents\":\"u32\"}}",
    ]);
    let answer = server.ask("textDocument/hover", "{}").expect("an answer");
    assert!(answer.contains("u32"), "got {answer}");
}

#[test]
fn an_answer_that_belongs_to_another_question_is_not_taken() {
    // Two questions in flight, answered out of order: each must find its
    // own. The second ask is the one whose id is 2.
    let server = canned(&[
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"second\":true}}",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"first\":true}}",
    ]);
    let answer = server.ask("textDocument/hover", "{}").expect("an answer");
    assert!(answer.contains("first"), "got {answer}");
}

#[test]
fn an_answer_that_never_comes_is_an_empty_answer() {
    // A keystroke must never wait on a server that has stopped
    // answering: what comes back is nothing, and quickly.
    let server = canned(&[]);
    let started = Instant::now();
    assert_eq!(server.ask("textDocument/hover", "{}"), None);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "waited {:?}",
        started.elapsed()
    );
}

#[test]
fn a_child_that_is_not_there_is_no_server() {
    // The ordinary case on a fresh machine. Not an error, not a dialog:
    // there is simply no completion, and the underlining carries on.
    assert!(Server::start("rustx-no-such-language-server").is_none());
}

#[test]
fn what_is_asked_is_written_with_an_id_of_its_own() {
    let server = canned(&["{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":null}"]);
    let _ = server.ask("textDocument/definition", "{\"x\":1}");
    let written = server.written();
    assert!(written.contains("\"id\":1"), "got {written}");
    assert!(
        written.contains("\"method\":\"textDocument/definition\""),
        "got {written}"
    );
    assert!(written.contains("Content-Length: "), "got {written}");
}

#[test]
fn a_notification_carries_no_id() {
    // `didOpen` is a notification: an id on it would be a question
    // nobody answers, and the client would wait for the answer.
    let server = canned(&[]);
    server.tell("textDocument/didOpen", "{}");
    let written = server.written();
    assert!(!written.contains("\"id\""), "got {written}");
}

#[test]
fn a_server_over_plain_streams_has_nothing_to_restart() {
    // Restarting is for a child, and a child is named by a command. A
    // server over two streams has no command, and says so rather than
    // pretending it started something.
    let server = canned(&[]);
    assert!(!server.restart());
}

#[test]
fn a_server_over_plain_streams_is_always_alive() {
    // There is no child to watch, so there is nothing for `alive` to
    // find dead. Whether it still answers is for `ask` to find out.
    let server = canned(&[]);
    assert!(server.alive());
}

#[test]
fn a_child_that_has_exited_is_found_by_alive() {
    // `rust-analyzer` can die without anyone calling `restart`: out of
    // memory, a panic, a kill to free a machine. `alive` is what tells
    // that apart from a child that is merely slow to answer — the
    // child here exits on its own, the moment it is done printing.
    let answer = framed("{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"capabilities\":{}}}");
    let script = std::env::temp_dir().join(format!(
        "rustx-exits-{}-{}.txt",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&script, answer.as_bytes()).expect("the answer is written");

    let path = script.display().to_string();
    let server = printing(&path).expect("a child");

    let found_dead = (0..200).any(|_| {
        if server.alive() {
            std::thread::sleep(Duration::from_millis(10));
            false
        } else {
            true
        }
    });
    assert!(found_dead, "the child should have exited and been noticed");
    let _ = std::fs::remove_file(&script);
}

#[test]
fn a_child_that_answers_initialize_is_held() {
    // The real handshake, without `rust-analyzer`: a child that prints
    // the answer to `initialize` and nothing else. What is proved is
    // that `start` writes the request, matches the answer by its id, and
    // keeps the process.
    let answer = framed("{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"capabilities\":{}}}");
    let script = std::env::temp_dir().join(format!(
        "rustx-initialize-{}-{}.txt",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&script, answer.as_bytes()).expect("the answer is written");

    let path = script.display().to_string();
    let server = printing(&path).expect("a child that answers");
    assert!(
        server.written().contains("\"method\":\"initialize\""),
        "got {}",
        server.written()
    );
    let _ = std::fs::remove_file(&script);
}

#[test]
fn a_question_that_finds_the_server_gone_restarts_it_and_asks_again() {
    // The bug report, word for word: `rust-analyzer` stops suddenly in
    // the editor, and takes this client's completion down with it for
    // the rest of the session. A child that answers the handshake and
    // then exits without a word — crashed, not merely slow — has to be
    // restarted rather than left for dead; and the restarted child
    // answers the very question that found the first one gone.
    let directory = std::env::temp_dir().join(format!(
        "rustx-revived-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&directory).expect("a directory for the fixture");

    std::fs::write(
        directory.join("handshake.txt"),
        framed("{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"capabilities\":{}}}"),
    )
    .expect("the handshake is written");
    std::fs::write(
        directory.join("answer.txt"),
        framed("{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"contents\":\"revived\"}}"),
    )
    .expect("the answer is written");
    // The first run answers the handshake only, and nothing after —
    // the crash. The second run (the restart) finds the flag already
    // there and answers both: the handshake it owes a fresh server,
    // and the question the first run never got to.
    // Le meme enchainement, dans le langage de scripts de la
    // plateforme : `cmd` n'existe que sur Windows.
    let argument = directory.display().to_string();
    let server = if cfg!(windows) {
        let script = directory.join("run.cmd");
        std::fs::write(
            &script,
            "@echo off\r\n\
         if exist \"%~1\\flag\" (\r\n\
         \x20   type \"%~1\\handshake.txt\"\r\n\
         \x20   type \"%~1\\answer.txt\"\r\n\
         ) else (\r\n\
         \x20   echo x> \"%~1\\flag\"\r\n\
         \x20   type \"%~1\\handshake.txt\"\r\n\
         )\r\n",
        )
        .expect("the script is written");
        Server::start_with("cmd", &["/c", &script.display().to_string(), &argument])
    } else {
        let script = directory.join("run.sh");
        std::fs::write(
            &script,
            "if [ -e \"$1/flag\" ]; then\n\
         cat \"$1/handshake.txt\"\n\
         cat \"$1/answer.txt\"\n\
         else\n\
         echo x > \"$1/flag\"\n\
         cat \"$1/handshake.txt\"\n\
         fi\n",
        )
        .expect("the script is written");
        Server::start_with("sh", &[&script.display().to_string(), &argument])
    }
    .expect("a child that answers the handshake");

    let answer = server
        .ask("textDocument/hover", "{}")
        .expect("the server was restarted and asked again, not left silent");
    assert!(answer.contains("revived"), "got {answer}");

    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_project_the_editor_named_is_the_one_it_is_started_in() {
    // `rust-analyzer` analyses a workspace. Started without one it
    // analyses nothing and answers every question with silence, which
    // looks exactly like a server that was never installed — so the root
    // the editor named has to reach it.
    let answer = framed("{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"capabilities\":{}}}");
    let script = std::env::temp_dir().join(format!(
        "rustx-rooted-{}-{}.txt",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&script, answer.as_bytes()).expect("the answer is written");

    let asked = rustx_lsp::downstream::handshake(Some("file:///c:/work/project"), &[]);
    assert!(
        asked.contains("\"rootUri\":\"file:///c:/work/project\""),
        "got {asked}"
    );
    assert!(asked.contains("workspaceFolders"), "got {asked}");

    // And without one, it says so rather than inventing a project.
    let loose = rustx_lsp::downstream::handshake(None, &[]);
    assert!(loose.contains("\"rootUri\":null"), "got {loose}");

    // The child that only prints an answer was told no root, and holds
    // none.
    let path = script.display().to_string();
    let held = printing(&path).expect("a child");
    assert!(held.root().is_none(), "nothing named a root");
    let _ = std::fs::remove_file(&script);
}

#[test]
fn the_projects_to_read_are_named_in_the_handshake() {
    // `rust-analyzer` would otherwise look for projects itself and find
    // the application, whose pages are included from inside a macro
    // expansion and so belong to no file it can answer about. Proved by
    // hand against a real `rust-analyzer`: the same page, included from
    // ordinary source, answers.
    let asked = rustx_lsp::downstream::handshake(
        Some("file:///c:/work"),
        &[std::path::PathBuf::from(
            r"C:\work\apps\counter\target\rustx-editor\Cargo.toml",
        )],
    );
    assert!(asked.contains("linkedProjects"), "got {asked}");
    assert!(
        asked.contains("C:/work/apps/counter/target/rustx-editor/Cargo.toml"),
        "a path a server cannot read: {asked}"
    );
}

#[test]
fn the_editors_text_document_capabilities_are_passed_on_and_nothing_else() {
    // Sent `{}`, rust-analyzer assumed no markdown, no snippets and no
    // resolve, so a completion never brought its own `use`.
    let editor = r#"{"workspace":{"configuration":true,"applyEdit":true},"window":{"workDoneProgress":true},"textDocument":{"diagnostic":{"dynamicRegistration":true},"hover":{"contentFormat":["markdown","plaintext"]},"completion":{"completionItem":{"snippetSupport":true,"resolveSupport":{"properties":["additionalTextEdits"]}}}},"experimental":{"snippetTextEdit":true}}"#;
    let passed = rustx_lsp::downstream::capabilities_for(editor);
    assert!(
        passed.contains(r#""contentFormat":["markdown","plaintext"]"#),
        "{passed}"
    );
    assert!(passed.contains(r#""resolveSupport""#), "{passed}");
    assert!(
        passed.contains(r#""positionEncodings":["utf-16"]"#),
        "{passed}"
    );
    for left_out in ["workspace", "window", "experimental", "configuration"] {
        assert!(!passed.contains(left_out), "{left_out} in {passed}");
    }
    assert!(rustx_lsp::wire::parse(&passed).is_some(), "{passed}");
    // Pushed diagnostics, which this server routes; nobody would pull.
    assert!(passed.contains(r#""diagnostic":null"#), "{passed}");

    let handshake = rustx_lsp::downstream::handshake_with(Some("file:///app"), &[], &passed);
    assert!(
        handshake.contains(&format!("\"capabilities\":{passed}")),
        "{handshake}"
    );
    // An editor that says nothing still gets UTF-16 positions.
    assert!(rustx_lsp::downstream::capabilities_for("{}").contains("utf-16"));
}

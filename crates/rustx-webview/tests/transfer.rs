//! What the page and the host move between them, in bytes and in time.
//!
//! The probe's `transfer` scenario registers natives that hand back what
//! they were given; the page times the round trip and says the numbers.
//! Release builds give the numbers `bench/README.md` quotes
//! (`cargo test --release -p rustx-webview --test transfer -- --nocapture`).

mod common;

use common::{folder, probe};

/// The page's side: timing, a base64 the way an application had to write
/// bytes before they had a type of their own, and the memory the host and
/// the web process peaked at while a transfer ran.
const HELPERS: &str = "
  // KiB the processes added, or `n/a` where the probe cannot measure them (it
  // measures on Linux only: `peak_rss_reset` says whether it could).
  let measured = false;
  const mib = (after, before) => (measured && after !== undefined ? ((after - before) / 1024).toFixed(1) : 'n/a');
  const say = (text) => window.ipc.postMessage(text);
  const pattern = (n) => { const a = new Uint8Array(n); for (let i = 0; i < n; i++) a[i] = (i * 31 + 7) & 255; return a; };
  const same = (a, b) => { if (a.length !== b.length) return false; for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false; return true; };
  const toBase64 = (bytes) => { let s = ''; for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 32768)); return btoa(s); };
  const fromBase64 = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
  const SIZES = [1024, 1048576, 16777216];
  const label = (n) => (n >= 1048576 ? n / 1048576 + 'MB' : n / 1024 + 'KB');
  // One timed transfer: `go` moves `bytes` and returns what came back. The
  // best of `runs` is reported (a first call pays for the page's warm-up), and
  // the memory is what the processes added above what they held before.
  const measure = (name, n, go, runs = 1) => {
    const bytes = pattern(n);
    measured = peak_rss_reset();
    const [host0, web0] = peak_rss();
    let best = Infinity, back;
    for (let i = 0; i < runs; i++) {
      const t0 = performance.now();
      back = go(bytes);
      best = Math.min(best, performance.now() - t0);
    }
    const [host, web] = peak_rss();
    say('transfer ' + name + ' ' + label(n) + ' ms=' + best.toFixed(1) + ' ok=' + same(bytes, back) + ' host_mib=' + mib(host, host0) + ' web_mib=' + mib(web, web0));
  };
";

fn page(script: &str) -> String {
    format!(
        "<!doctype html><div id=\"app\"></div><script>{HELPERS}(async () => {{ {script} }})();</script>"
    )
}

/// What the host says of its own work, with `RUSTX_TRACE=1`.
fn traced(run: &common::Run) {
    for line in run.stderr.lines().filter(|l| l.contains("rustx: native `")) {
        println!("{line}");
    }
}

fn numbers(run: &common::Run) -> Vec<String> {
    run.messages
        .iter()
        .filter(|m| m.starts_with("transfer "))
        .cloned()
        .collect()
}

/// The baseline: bytes as base64 text through a native, both ways, in the
/// address (1 KB) and in a request body (1 MB, 16 MB).
#[test]
fn json_round_trips_of_a_kilobyte_a_megabyte_and_sixteen_megabytes_arrive_whole() {
    let root = folder(
        "transfer-json",
        &page(
            "const warm = (go) => go(pattern(1024));
             warm((bytes) => fromBase64(echo_text(toBase64(bytes))));
             for (const n of SIZES) measure('json-base64', n, (bytes) => fromBase64(echo_text(toBase64(bytes))), n > 1048576 ? 1 : 5);
             // A list of numbers is what a page would send without base64.
             for (const n of [1024, 1048576]) measure('json-list', n, (bytes) => Uint8Array.from(echo_list(Array.from(bytes))), 3);
             say('done');",
        ),
    );
    let run = probe(&root, &["--scenario", "transfer", "--seconds", "60"], &[]);
    let lines = numbers(&run);
    for line in &lines {
        println!("{line}");
    }
    assert_eq!(lines.len(), 5, "{:?}\n{}", run.messages, run.stderr);
    assert!(
        lines.iter().all(|line| line.contains("ok=true")),
        "{lines:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Without `linux-body` a 16 MB request body is empty by the time it
/// reaches the host: the answer would not be the argument.
#[test]
fn a_sixteen_megabyte_request_body_reaches_the_host() {
    let root = folder(
        "transfer-body",
        &page(
            "const big = 'x'.repeat(16 * 1024 * 1024);
             say('echoed=' + (echo_text(big) === big));",
        ),
    );
    let run = probe(&root, &["--scenario", "transfer", "--seconds", "30"], &[]);
    assert!(
        run.messages.iter().any(|m| m == "echoed=true"),
        "{:?}\n{}",
        run.messages,
        run.stderr
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Bytes as bytes, through a synchronous and an asynchronous native.
#[test]
fn bytes_cross_both_ways_as_bytes_and_come_back_whole() {
    let root = folder(
        "transfer-bytes",
        &page(
            "const sync = (bytes) => new Uint8Array(echo_bytes(bytes));
             const later = async (n) => {
               const bytes = pattern(n);
               peak_rss_reset();
               const [host0, web0] = peak_rss();
               let best = Infinity, back;
               for (let i = 0; i < (n > 1048576 ? 1 : 5); i++) {
                 const t0 = performance.now();
                 back = new Uint8Array(await echo_bytes_async(bytes));
                 best = Math.min(best, performance.now() - t0);
               }
               const [host, web] = peak_rss();
               say('transfer async-bytes ' + label(n) + ' ms=' + best.toFixed(1) + ' ok=' + same(bytes, back) + ' host_mib=' + ((host - host0) / 1024).toFixed(1) + ' web_mib=' + ((web - web0) / 1024).toFixed(1));
             };
             const warm = (go) => go(pattern(1024));
             warm(sync);
             for (const n of SIZES) measure('bytes', n, sync, n > 1048576 ? 1 : 5);
             for (const n of SIZES) await later(n);
             // A view on part of a buffer sends the part; a DataView and a Float32Array are bytes too.
             const whole = pattern(100);
             say('view=' + same(new Uint8Array(echo_bytes(whole.subarray(10, 20))), whole.slice(10, 20)));
             say('float=' + (new Uint8Array(echo_bytes(new Float32Array([1, 2]))).length === 8));
             // Bytes inside a list and a record, both ways; text and numbers beside them.
             const got = describe(1, 'x', [pattern(5), { deep: pattern(7).buffer, n: 2 }]);
             say('lengths=' + got.lengths.join(','));
             say('bytes=' + (got.bytes instanceof ArrayBuffer) + ':' + new Uint8Array(got.bytes).join(','));
             say('text=' + (got.text === 'é\u{1F980}'));
             say('plain=' + (echo_text('é\u{1F980} \u{2028}') === 'é\u{1F980} \u{2028}') + ',' + (await echo_text_async('ü') === 'ü'));
             say('done');",
        ),
    );
    let run = probe(&root, &["--scenario", "transfer", "--seconds", "60"], &[]);
    let lines = numbers(&run);
    traced(&run);
    for line in &lines {
        println!("{line}");
    }
    let said = |prefix: &str| run.messages.iter().find(|m| m.starts_with(prefix));
    assert_eq!(
        said("view="),
        Some(&"view=true".to_string()),
        "{:?}\n{}",
        run.messages,
        run.stderr
    );
    assert_eq!(said("float="), Some(&"float=true".to_string()));
    assert_eq!(said("lengths="), Some(&"lengths=5,7".to_string()));
    assert_eq!(said("bytes="), Some(&"bytes=true:1,2,3,250".to_string()));
    assert_eq!(said("text="), Some(&"text=true".to_string()));
    assert_eq!(said("plain="), Some(&"plain=true,true".to_string()));
    assert_eq!(lines.len(), 6, "{lines:?}");
    assert!(
        lines.iter().all(|line| line.contains("ok=true")),
        "{lines:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A stream of 1 MB chunks at 60 a second: every chunk arrives, in order,
/// and memory is the queue's, not the stream's.
#[test]
fn a_stream_of_six_hundred_megabyte_chunks_arrives_in_order_within_bounded_memory() {
    let root = folder(
        "transfer-stream",
        &page(
            "const id = stream_start(600, 1 << 20, 60);
             measured = peak_rss_reset();
             const [host0, web0] = peak_rss();
             const t0 = performance.now();
             let count = 0, inOrder = true, sizes = true;
             for await (const chunk of rustx.stream(id)) {
               const view = new DataView(chunk);
               if (view.getUint32(0, true) !== count) inOrder = false;
               if (chunk.byteLength !== (1 << 20) || new Uint8Array(chunk)[chunk.byteLength - 1] !== count % 251) sizes = false;
               count++;
             }
             const seconds = (performance.now() - t0) / 1000;
             const [host, web] = peak_rss();
             say('stream count=' + count + ' in_order=' + inOrder + ' whole=' + sizes + ' seconds=' + seconds.toFixed(1) + ' host_mib=' + mib(host, host0) + ' web_mib=' + mib(web, web0));
             say('done');",
        ),
    );
    let run = probe(&root, &["--scenario", "transfer", "--seconds", "40"], &[]);
    let line = run
        .messages
        .iter()
        .find(|m| m.starts_with("stream "))
        .unwrap_or_else(|| panic!("{:?}\n{}", run.messages, run.stderr));
    println!("{line}");
    assert!(
        line.contains("count=600 in_order=true whole=true"),
        "{line}"
    );
    let value = |key: &str| -> &str {
        line.split(&format!("{key}="))
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .unwrap_or_else(|| panic!("no {key} in: {line}"))
    };
    let seconds: f64 = value("seconds")
        .parse()
        .unwrap_or_else(|_| panic!("{line}"));
    assert!(seconds < 20.0, "{line}");
    // 600 MB went through: what stayed is a few chunks, not hundreds. Memory
    // is measured where the probe can read it (Linux: `/proc` for the host
    // and the web process, whose memory is the engine's own). WebView2 and
    // WKWebView keep their web content in processes that are not this
    // one's children, and Windows and macOS have no peak that can be reset
    // between two transfers, so there the probe says `n/a` and the test says
    // that it is what it must say: a number there would be a wrong one.
    if cfg!(target_os = "linux") {
        let mib = |key: &str| -> f64 {
            value(key)
                .parse()
                .unwrap_or_else(|_| panic!("{key} was not measured on Linux: {line}"))
        };
        assert!(mib("host_mib") < 100.0 && mib("web_mib") < 150.0, "{line}");
    } else {
        assert!(
            value("host_mib") == "n/a" && value("web_mib") == "n/a",
            "memory is measured on Linux only: {line}"
        );
    }
    assert!(
        run.reports
            .iter()
            .any(|(k, v)| k == "stream_ended" && v == "sent 600"),
        "{:?}",
        run.reports
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A page that does not read holds the producer back at the queue's size.
#[test]
fn a_page_that_does_not_read_holds_the_producer_at_the_queue_and_one_read_makes_room() {
    let root = folder(
        "transfer-backpressure",
        &page(
            "const [id, accepted] = stream_fill(3);
             say('accepted=' + accepted);
             say('more_before=' + stream_more());
             const seen = [];
             const reader = rustx.stream(id)[Symbol.asyncIterator]();
             for (let i = 0; i < 4; i++) {
               const { value } = await reader.next();
               seen.push(new DataView(value).getUint32(0, true));
               if (i === 0) say('more_after_read=' + stream_more());
             }
             say('order=' + seen.join(','));
             stream_finish();
             const end = await reader.next();
             say('ended=' + end.done);",
        ),
    );
    let run = probe(&root, &["--scenario", "transfer", "--seconds", "20"], &[]);
    assert_eq!(
        run.messages,
        vec![
            "accepted=3",
            "more_before=false",
            "more_after_read=true",
            "order=0,1,2,99",
            "ended=true"
        ],
        "{}",
        run.stderr
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Closing the window ends the stream, and the thread that sends is told.
#[test]
fn closing_the_window_in_the_middle_of_a_stream_ends_it_for_the_sender() {
    let root = folder(
        "transfer-close",
        &page(
            "const id = stream_start(100000, 1 << 16, 200);
             let count = 0;
             for await (const chunk of rustx.stream(id)) {
               if (++count === 5) order('close');
             }
             say('unreachable=' + count);",
        ),
    );
    let run = probe(&root, &["--scenario", "transfer", "--seconds", "30"], &[]);
    assert!(
        run.reports
            .iter()
            .any(|(k, v)| k == "stream_ended" && v.starts_with("closed after")),
        "reports {:?}, messages {:?}, done {}, success {}\n{}",
        run.reports,
        run.messages,
        run.done,
        run.success,
        run.stderr
    );
    let _ = std::fs::remove_dir_all(root);
}

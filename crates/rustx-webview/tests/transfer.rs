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
    peak_rss_reset();
    const [host0, web0] = peak_rss();
    let best = Infinity, back;
    for (let i = 0; i < runs; i++) {
      const t0 = performance.now();
      back = go(bytes);
      best = Math.min(best, performance.now() - t0);
    }
    const [host, web] = peak_rss();
    say('transfer ' + name + ' ' + label(n) + ' ms=' + best.toFixed(1) + ' ok=' + same(bytes, back) + ' host_mib=' + ((host - host0) / 1024).toFixed(1) + ' web_mib=' + ((web - web0) / 1024).toFixed(1));
  };
";

fn page(script: &str) -> String {
    format!(
        "<!doctype html><div id=\"app\"></div><script>{HELPERS}(async () => {{ {script} }})();</script>"
    )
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

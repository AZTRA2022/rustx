//! A frame's JavaScript stays within a budget: a burst of due timers is
//! spread over frames, and a handler that never returns is stopped after
//! the long-task limit, the page carrying on.
#![cfg(feature = "js")]

use serde_json::json;
use std::time::{Duration, Instant};

fn session(script: &str) -> rustx_native::NativeDoc {
    // SAFETY: the same value from every test of this binary, set before any
    // engine starts and reads it.
    unsafe { std::env::set_var("RUSTX_LONG_TASK_MS", "300") };
    let html = blitz_html::HtmlDocument::from_html(
        "<html><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.set_scripts(vec![format!(
        "window.__rustx_react = {{ mount(name, container) {{ {script} }}, unmount() {{}} }};"
    )]);
    doc.apply(&[json!(["by", 1, "app"]), json!(["fm", 1, "P", {}, []])]);
    doc.run_js();
    doc
}

#[test]
fn a_burst_of_due_timers_is_spread_over_frames() {
    // 100 timeouts of 2 ms each, all due at once: 200 ms of work.
    let mut doc = session(
        "let left = 100; \
         for (let i = 0; i < 100; i++) setTimeout(() => { \
           const end = Date.now() + 2; while (Date.now() < end) {} \
           if (--left === 0) { const d = document.createElement('i'); d.id = 'done'; document.body.appendChild(d); } \
         }, 0);",
    );
    std::thread::sleep(Duration::from_millis(5));
    let mut frames = 0;
    let mut longest = Duration::ZERO;
    let until = Instant::now() + Duration::from_secs(20);
    while doc.id_of_selector("#done").is_none() && Instant::now() < until {
        let started = Instant::now();
        doc.run_js();
        longest = longest.max(started.elapsed());
        frames += 1;
    }
    assert!(doc.id_of_selector("#done").is_some(), "the timers all ran");
    assert!(frames >= 10, "spread over {frames} frames");
    // The budget (8 ms) plus the one timer that crossed it, and the rest
    // of the frame's work, with room for a loaded machine.
    assert!(
        longest < Duration::from_millis(60),
        "longest frame {longest:?}"
    );
}

#[test]
fn a_handler_that_never_returns_is_stopped_and_the_page_carries_on() {
    let mut doc = session(
        "setTimeout(() => { while (true) {} }, 0); \
         setTimeout(() => { const d = document.createElement('i'); d.id = 'after'; document.body.appendChild(d); }, 50);",
    );
    let started = Instant::now();
    let until = started + Duration::from_secs(20);
    while doc.id_of_selector("#after").is_none() && Instant::now() < until {
        doc.run_js();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(doc.id_of_selector("#after").is_some(), "the page went on");
    assert!(started.elapsed() < Duration::from_secs(5));
}

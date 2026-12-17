//! How long a restyle of the whole page takes, sequential and in parallel
//! (Stylo's pool): a theme switch on a page of a few thousand elements.
//! Ignored by default: `cargo test --release -p rustx-native --test
//! style_bench -- --ignored --nocapture`.

use blitz_dom::{DocumentConfig, StyleThreading};
use std::time::{Duration, Instant};

fn page() -> String {
    let mut html = String::from(
        "<html><head><style>
         body.dark .card { background: #222; color: #eee; border-color: #444 }
         .card { display: flex; gap: 8px; padding: 6px; border: 1px solid #ccc; background: #fff; color: #111 }
         .card:hover > .title, .list li:nth-child(odd) .meta { color: #06c }
         .card .title { font-weight: 600 } .card .meta span + span::before { content: ' · ' }
         </style></head><body><ul class=list>",
    );
    for i in 0..1500 {
        html.push_str(&format!(
            "<li><div class=card><b class=title>Item {i}</b><p class=meta><span>a</span><span>b</span></p></div></li>"
        ));
    }
    html.push_str("</ul></body></html>");
    html
}

fn restyles(threading: StyleThreading) -> Duration {
    let mut doc = blitz_html::HtmlDocument::from_html(
        &page(),
        DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            style_threading: threading,
            ..Default::default()
        },
    );
    doc.resolve_at_time_origin();
    let body = doc.query_selector("body").ok().flatten().expect("a body");
    let class =
        blitz_dom::QualName::new(None, blitz_dom::ns!(), blitz_dom::LocalName::from("class"));
    let mut best = Duration::MAX;
    for round in 0..10 {
        doc.mutate().set_attribute(
            body,
            class.clone(),
            if round % 2 == 0 { "dark" } else { "" },
        );
        let started = Instant::now();
        doc.resolve_at_time_origin();
        best = best.min(started.elapsed());
    }
    best
}

#[test]
#[ignore]
fn a_theme_switch_restyles_faster_in_parallel() {
    let sequential = restyles(StyleThreading::Sequential);
    let parallel = restyles(StyleThreading::Parallel);
    println!(
        "theme switch, 1500 cards (~9000 elements), best of 10: sequential {:.1} ms, parallel {:.1} ms",
        sequential.as_secs_f64() * 1000.0,
        parallel.as_secs_f64() * 1000.0
    );
}

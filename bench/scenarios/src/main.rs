//! The benchmark scenarios of `docs/benchmark-methodology.md` §3, one route
//! each, in one program so they share one build:
//!
//! | route | scenario |
//! |---|---|
//! | `/` | 1, empty window: one `div`, no text |
//! | `/counter` | 2, counter |
//! | `/list1k` | 3, 1 000 elements |
//! | `/list10k` | 4, 10 000 elements |
//! | `/theme` | 11, theme switch over 1 000 cards |
//! | `/text` | 9, large text: 2 000 paragraphs |
//! | `/virtual100k` | 100 000 rows through `rustx::virtual_list` |
//!
//! `RUSTX_BENCH_ROUTE` picks the route the window opens on;
//! `RUSTX_BENCH_SIZE=<w>x<h>` its size (default 800x600).
use rustx::{App, Config};

#[rustx::main]
fn main() -> Result<(), rustx::Error> {
    let route = std::env::var("RUSTX_BENCH_ROUTE").unwrap_or_else(|_| "/".to_string());
    let (width, height) = std::env::var("RUSTX_BENCH_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((800, 600));
    App::new(Config::new("rustx-bench").size(width, height).start(&route))?.run()
}

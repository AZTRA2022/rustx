# The same counter, twice

`counter-rustx` and `counter-gpui` draw the same window: a title, a number,
and a button that adds one. Each is a project of its own (outside the
workspace), built with the same release profile, so that what is compared
is the framework and not the settings.

```sh
cd bench/counter-rustx && cargo build --release
cd bench/counter-gpui  && cargo build --release
```

What is measured, and how, is in the docs: `site/content/docs/getting-started/performance.mdx`.

## Input latency (rustx 0.7 roadmap, plan 1)

`RUSTX_LATENCY_LOG=1` prints, for each click, key or wheel turn, where its
milliseconds went until the paint that showed its effect reached `present`
(a click counts from the button's release, when it acts; a key from its
press). 20 clicks on `counter-rustx` (release build, CPU painter, Intel
Haswell i5, X11):

| | median | p95 | worst |
|---|---|---|---|
| 0.6.1: a paint waits until 16.6 ms after the last one | 5.3 ms | 6.1 ms | 18.4 ms |
| input paints are never held by the pacing | 1.9 ms | 2.2 ms | 2.2 ms |

The worst case of 0.6.1 is a click held a whole frame by the animation
pacing. The display then adds its own refresh (up to 16.7 ms at 60 Hz),
for every program alike.

## Webview transfers (rustx 0.7 roadmap, plan 5)

`crates/rustx-webview/tests/transfer.rs` moves bytes between a page and the host
through a native, both ways, and times the round trip in the page (best of 5 for
1 KB and 1 MB, one run at 16 MB). Memory is the peak resident size the host
process and the web process added while it ran (`VmHWM` after resetting it
through `/proc/<pid>/clear_refs`). Release build, WebKitGTK 2.52.6 under Xvfb,
Intel Haswell i5, 7 GB:

```sh
cargo test --release -p rustx-webview --test transfer -- --nocapture --test-threads=1
```

Before (bytes as JSON: base64 text, or a list of numbers), with wry's `linux-body`
on (without it a request body is empty on Linux and every argument over 200,000
characters arrived as nothing):

| JSON, base64 text | 1 KB | 1 MB | 16 MB |
|---|---|---|---|
| round trip | 1 ms | 71 ms | 1559 ms |
| host memory added | 0.2 MiB | 14.6 MiB | 141.7 MiB |
| web process memory added | 0.7 MiB | 140.7 MiB | 358.5 MiB |

| JSON, list of numbers | 1 KB | 1 MB |
|---|---|---|
| round trip | 1 ms | 562 ms |
| host memory added | 0.2 MiB | 94.4 MiB |

(16 MB as a list of numbers is 16 million values of 32 bytes in the host and as many
in the page: not attempted on a 7 GB machine.)

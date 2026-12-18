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

After (bytes as bytes, same run, same machine): `echo_bytes` is a synchronous native
that returns its argument, `echo_bytes_async` an asynchronous one.

| bytes | 1 KB | 1 MB | 16 MB |
|---|---|---|---|
| synchronous native, round trip | under 1 ms | 14 ms | 378 ms |
| asynchronous native, round trip | 22 ms (first fetch) | 33 ms | 314 ms |
| JSON base64, for comparison | 1 ms | 75 ms | 1645 ms |
| host memory added, sync / async / JSON | 0.1 / 2.7 / 0.2 MiB | 12.9 / 4.4 / 14.7 MiB | 95.7 / 71.3 / 142.7 MiB |
| web process memory added, sync / async / JSON | 0.4 / 17.6 / 0.7 MiB | 26.8 / 4.9 / 121.9 MiB | 119.0 / 3.1 / 354.8 MiB |

At 16 MB: 4.4 times faster than base64 JSON for a synchronous native, 5.2 times for an
asynchronous one. The host spends about 3 ms decoding and nothing encoding the reply
(`RUSTX_TRACE=1` prints it); the rest is WebKitGTK's transfer and, for a synchronous
native, the page turning a text of 16 million characters back into bytes. The 1 KB
asynchronous figure is the first `fetch` of the page, not a steady cost. In memory, neither
path is under 3 times the payload on the host (the request body is read into a growing
buffer by wry, then the reply is copied once more into WebKitGTK's own).

Streams (`a_stream_of_six_hundred_megabyte_chunks...`): 600 chunks of 1 MB at 60 a second
arrive in order in 10.0 s; the host's memory grows by 16.4 MiB and the web process's by
58.1 MiB over the 600 MB that went through.

Aztra's own transfers (file manager listing, image previews) were not timed: Aztra is
not in this repository.

---
objective: "In webview mode, bytes cross between the page and Rust as bytes, in both directions, with one copy and no JSON, base64 or percent-encoding, on Linux, Windows and macOS."
status: pending
---

# Plan: Binary IPC for webview mode (rustx 0.7, 5 of 5)

Source: rustx 0.7 roadmap, item 5 (conversation of 2026-12-17): binary zero-copy IPC for webview mode; measured on Aztra and on the GPUI comparison bench.

## Phases

| #   | Phase                                     | File                         | Depends on |
| --- | ----------------------------------------- | ---------------------------- | ---------- |
| 1   | Transfer benchmark and request-body check | [`phase-1.md`](./phase-1.md) | none       |
| 2   | A bytes value                             | [`phase-2.md`](./phase-2.md) | 1          |
| 3   | Bytes on the wire                         | [`phase-3.md`](./phase-3.md) | 2          |
| 4   | Streams from Rust to the page             | [`phase-4.md`](./phase-4.md) | 3          |
| 5   | Numbers, docs and gates                   | [`phase-5.md`](./phase-5.md) | 4          |

## External sources

| URL | What it settled |
| --- | --- |
| https://docs.rs/wry/0.57/wry/ | feature `linux-body` (needs WebKitGTK ≥ 2.40) is what makes a custom protocol receive a request body on Linux; it is off by default |
| https://webkitgtk.org/reference/webkit2gtk/stable/method.URISchemeRequest.get_http_body.html | the WebKitGTK call behind `linux-body`, available from 2.40 |
| https://developer.mozilla.org/en-US/docs/Web/API/XMLHttpRequest/responseType | `responseType = "arraybuffer"` gives the page the response bytes without text decoding |

## Impact

| Category | Verdict and evidence | Handled in |
| --- | --- | --- |
| runtime | unverified: `linux-body` raises the WebKitGTK floor to 2.40; this machine has 2.52.6, Debian 13 and Ubuntu 24.04 ship newer than 2.40, Ubuntu 22.04 must be checked; phase 1 runs the check in an `ubuntu:22.04` and a `debian:13` container in CI, and the `.deb` declares the floor | 1 |
| regression | medium: natives already travel over the custom protocol (`crates/rustx-webview/src/host/webview.rs:656` `NATIVE_PATH`, `native()`), arguments as JSON in the address under 200,000 characters because WebKitGTK gives no body (`assets/interpreter.js:328`), called with a synchronous XHR; async natives go through `window.ipc.postMessage` as JSON (`interpreter.js:20`); covered by `crates/rustx-webview/tests/page.rs` (no native call in `tests/host.rs`) | 1 |
| architecture | today every value is JSON text (`protocol::json_to_value`, `value_to_json`, `rustx_dom::Value` has no bytes); it adds `Value::Bytes`, a binary request/response path on the same protocol, and a pull channel for Rust-to-page streams | 2, 3, 4 |
| documentation | `site/content/docs` natives page (bytes arguments and results, streams), `CHANGELOG.md`, `engines.mdx` (WebKitGTK floor) | 5 |

## Rules

| Rule | Why it applies |
| --- | --- |
| No JS network fetch in native; network goes through Rust commands | streams must not become a general network door; only the app's own origin may use them (`Policy::ipc_allowed`) |
| Reuse distro packages (memory: reuse-distro-packages) | the `.deb` depends on the distro's WebKitGTK; the floor is declared, not bundled |
| One cargo build at a time, `-j 2` | each phase builds |
| No `Co-Authored-By: Claude` in commits | each phase ends in a commit |

## Decisions

| Decision | Why |
| --- | --- |
| "Zero-copy" means one copy: the page runs in another process, so bytes cross once through the webview's own channel, never through text | true zero-copy across processes is not offered by WebKitGTK, WebView2 or WKWebView |
| Same custom protocol as natives, not a second transport | one origin check, one code path, works on the three systems |
| Synchronous natives read bytes with `overrideMimeType("text/plain; charset=x-user-defined")`; asynchronous natives and streams use `fetch` (an `ArrayBuffer`) | a synchronous XHR cannot set `responseType = "arraybuffer"` in a window |
| Streams use `with_asynchronous_custom_protocol` | a long poll on the synchronous protocol (`webview.rs:367`) would block the event loop |
| `Value::Bytes(Vec<u8>)`, no `bytes` crate | no new dependency in rustx-dom; every exhaustive `match` on `Value` in the workspace is updated in phase 2 |

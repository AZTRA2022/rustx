---
status: pending
---

# Instruction: Streams from Rust to the page

## Architecture projection

```txt
.
├── crates/rustx-webview/src/
│   ├── stream.rs ✅
│   └── host/webview.rs ✏️
└── crates/rustx/src/lib.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | Rust pushes 60 frames a second of 1 MB (a video preview, a file read) | the page reads them through `rustx.stream(id)` without `evaluate_script` | system |
| Edge case | the page stops reading | Rust side sees back-pressure (bounded queue), no unbounded memory | system |
| Edge case | window closed mid-stream | stream ends, sender gets an error | system |

## Tasks to do

### `1)` A pull channel on the protocol

> Rust-to-page data without injecting script text.

1. `stream.rs`: `rustx::stream::open() -> (StreamId, Sender)`, bounded queue; `GET /__rustx/stream/<id>` returns the next chunk (long poll), served through `with_asynchronous_custom_protocol` in `webview.rs` so it never blocks the event loop.
2. `interpreter.js` helper `rustx.stream(id)` as an async iterator of `ArrayBuffer`s.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | a test streams 600 chunks of 1 MB in under 20 s on CI with RSS bounded by the queue size; closing the window ends the stream |

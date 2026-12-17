---
status: pending
---

# Instruction: Bytes on the wire

## Architecture projection

```txt
.
├── crates/rustx-webview/src/host/webview.rs ✏️
└── crates/rustx-webview/assets/interpreter.js ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | page passes a `Uint8Array` of 16 MB to a native | Rust receives `Value::Bytes` of 16 MB, one copy | system |
| Happy path | native returns 16 MB | page gets an `ArrayBuffer`, `responseType = "arraybuffer"` | system |
| Edge case | a page of another origin calls | refused as today | system |

## Tasks to do

### `1)` Binary requests and responses

> No text step for bytes.

1. `interpreter.js`: when an argument holds an `ArrayBuffer` or typed array, send the frame format as the body with `application/x-rustx-frame`; synchronous natives read the reply with `overrideMimeType("text/plain; charset=x-user-defined")` and decode bytes from the text's low bytes; asynchronous natives move from `window.ipc.postMessage` to `fetch` on the same path and get an `ArrayBuffer`.
2. `webview.rs::native`: accept the frame body, reply with a frame when the result holds bytes, JSON otherwise.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | `tests/transfer.rs`: 16 MB both ways at least 5× faster than the JSON baseline and peak RSS under 3× the payload on the three systems; foreign-origin test still refused |

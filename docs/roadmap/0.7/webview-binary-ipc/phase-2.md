---
status: done
---

# Instruction: A bytes value

## Architecture projection

```txt
.
├── crates/rustx-dom/src/value.rs ✏️
└── crates/rustx-webview/src/protocol.rs ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | a native returns `Value::Bytes(vec)` | the page gets an `ArrayBuffer` | system |
| Edge case | bytes inside a list or record | JSON path still works: bytes become a reference to a side buffer, not base64 | system |
| Edge case | existing natives returning text and numbers | unchanged | system |

## Tasks to do

### `1)` `Value::Bytes`

> Bytes are a value like the others.

1. `rustx-dom`: `Value::Bytes(Vec<u8>)` with `bytes()` accessor and `From<Vec<u8>>`; update every exhaustive `match` on `Value` in the workspace (found with `cargo check`).
2. `protocol.rs`: when a value holds bytes, encode as a small JSON header plus the raw buffers (length-prefixed frame).

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | unit tests round-trip lists and records with nested bytes through the frame format without base64; existing `protocol` tests pass |

## Result

- `rustx_dom::Value::Bytes(Vec<u8>)` with `as_bytes()`, `From<Vec<u8>>`, `From<&[u8]>`; `text()` reads it as lossy UTF-8, `truth()` is "not empty", `number()` and `get()` say nothing. The only exhaustive matches on `Value` in the workspace were in `rustx-dom/src/value.rs` and `rustx-webview/src/protocol.rs` (`cargo check` of both is clean; the workspace gate runs in phase 5).
- Frame (`protocol::encode_frame` / `decode_frame`, `FRAME_TYPE = application/x-rustx-frame`): `u32` little-endian header length, a JSON header `{"v": value with bytes as {"__rustx_bytes": i}, "n": [lengths]}`, the buffers back to back. Raw bytes, no base64. A record whose only field is `__rustx_bytes` is refused when framing (it would read back as bytes). `value_to_json` of bytes is the new `WireError::BytesAsText`.
- Edge: a native that returns only bytes needs no frame: phase 3 sends them as the raw reply body.
- Tests (`tests/protocol.rs::frames`, `rustx-dom/tests/value.rs`): nested bytes round trip, size proves no base64, every truncation of a frame is an error, lying lengths and placeholders are errors; the existing protocol tests pass.
- Records come back with their fields sorted, as through the JSON path (serde_json without `preserve_order`): unchanged by this phase.

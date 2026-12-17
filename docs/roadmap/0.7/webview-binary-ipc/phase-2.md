---
status: pending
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

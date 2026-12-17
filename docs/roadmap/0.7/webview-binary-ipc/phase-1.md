---
status: pending
---

# Instruction: Transfer benchmark and request-body check

## Architecture projection

```txt
.
├── crates/rustx-webview/tests/
│   └── transfer.rs ✅
├── crates/rustx-webview/Cargo.toml ✏️
├── crates/rustx-cli/src/deb.rs ✏️
├── .github/workflows/ci.yml ✏️
└── bench/README.md ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Setup | a page calling a native with 1 KB, 1 MB and 16 MB of data, both directions | baseline ms and peak RSS | system |
| Happy path | `wry` with `linux-body` on Linux | a POST body reaches `native()` | system |
| Edge case | CI Ubuntu runner and a Debian 13 container | WebKitGTK version printed; body arrives | system |

## Tasks to do

### `1)` Baseline transfers

> Know what JSON costs now.

1. `tests/transfer.rs`: round trips at three sizes; record ms and peak RSS in `bench/README.md`.

### `2)` Request bodies on Linux

> Without them, large uploads stay text in the address.

1. CI: a job step in `ubuntu:22.04` and `debian:13` containers printing the WebKitGTK version.
2. `deb.rs`: `WEBVIEW_NEEDS` (`:71`) becomes `libwebkit2gtk-4.1-0 (>= 2.40)`.
3. Enable wry's `linux-body` for Linux in `crates/rustx-webview/Cargo.toml`; test a 16 MB POST body arrives; print the WebKitGTK version in CI.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | `bench/README.md` lists JSON round-trip times at 1 KB, 1 MB, 16 MB on Linux |
| 2 | the body test passes on the CI Linux runner; the WebKitGTK floor (2.40) is confirmed or the plan's runtime row is updated |

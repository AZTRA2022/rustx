---
status: pending
---

# Instruction: Webview fallback, docs and gates

## Architecture projection

```txt
.
├── CHANGELOG.md ✏️
├── vendor/README.md ✏️
├── crates/rustx-webview/src/host/webview.rs ✏️
└── site/content/docs/
    ├── guides/painted-elements.mdx ✅
    └── getting-started/engines.mdx ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Edge case | the same app run with the webview engine | the element shows a message naming the native engine, the page works | system |
| Happy path | docs build | guide page renders with a working example | cli |

## Tasks to do

### `1)` Webview behaviour

> No silent blank box.

1. `webview.rs`: `<rustx-paint>` renders a visible "needs the native engine" placeholder and a console warning.

### `2)` Docs

> How to write a painted element, when to use one.

1. `guides/painted-elements.mdx`, `engines.mdx`, `vendor/README.md` (blitz changes), `CHANGELOG.md`.

### `3)` Contributor checks

> Green before the pull request.

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/headless.sh`; CI green on the three systems; forks republished in order.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | webview test shows the placeholder text |
| 2 | the site builds and the guide's example compiles in CI |
| 3 | every gate passes locally and in CI |

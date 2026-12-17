---
status: pending
---

# Instruction: Numbers, docs and gates

## Architecture projection

```txt
.
├── CHANGELOG.md ✏️
├── bench/README.md ✏️
└── site/content/docs/getting-started/engines.mdx ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | rerun phase 1 benchmark | before/after table | cli |

## Tasks to do

### `1)` Measure and document

> Shown, not claimed.

1. `bench/README.md` before/after, and Aztra's largest native transfers (file manager listing, image previews) timed before/after; natives docs page (bytes, streams); `engines.mdx` (WebKitGTK ≥ 2.40); `CHANGELOG.md`.

### `2)` Contributor checks

> Green before the pull request.

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/headless.sh`; CI green on the three systems.

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | docs show the measured transfer times and the WebKitGTK floor |
| 2 | every gate passes locally and in CI |

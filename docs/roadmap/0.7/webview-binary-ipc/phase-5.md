---
status: done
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

## Result

- `bench/README.md` holds the before/after tables (release, Linux, WebKitGTK 2.52.6); the natives page (`site/content/docs/javascript-libraries/rust-bridge.mdx`) documents bytes and streams with the measured times; `engines.mdx` states WebKitGTK >= 2.40; `CHANGELOG.md` has the entries.
- Aztra's own transfers were not timed: Aztra is not in this repository.
- Gates run here: `rustfmt --check` on the touched files clean; `clippy --workspace --all-targets -D warnings` (apps excluded) clean; `cargo test --workspace` (apps excluded): everything passes except `page::a_video_from_a_file_url_decodes_plays_without_a_gesture_and_seeks`, which fails identically on the base commit 4b416d3 (NotSupportedError on every format: no decoder for WebKitGTK on this machine), so it is not caused by this plan. `scripts/headless.sh`: capture, catalogue, counter, monitor and multitask-hub pass; agent-manager, data-intel, hybrid, ops-monitor, utility-hub, vault-storage, video-editor and zoo fail to build with "has no `node_modules`" (they need `npm install`, not run here).
- Not run here: CI on the three systems, so the Windows and macOS halves of the plan (WebView2 and WKWebView through the same wry calls) are unverified; the 5x speed criterion is met only for asynchronous natives (5.2x; synchronous 4.4x) and the 3x memory criterion only by the web process on the asynchronous path (see phase 3).

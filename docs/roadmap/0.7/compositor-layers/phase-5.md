---
status: in-progress
---

# Instruction: Numbers, docs and gates

## Architecture projection

```txt
.
├── CHANGELOG.md ✏️
├── bench/README.md ✏️
├── bench/counter-gpui/src/main.rs ✏️
├── bench/counter-rustx/app/page.rsx ✏️
├── vendor/README.md ✏️
└── site/content/docs/getting-started/
    ├── engines.mdx ✏️
    └── performance.mdx ✏️
```

## Test Scope

| Scenario | Action | Observable outcome | Actor |
| --- | --- | --- | --- |
| Happy path | scroll benchmarks on Aztra settings, a 5,000-row list, GPUI's equivalent list | fps and ms per frame, CPU and GPU | cli |

## Tasks to do

### `1)` Measure and document

> Shown, not claimed.

1. Add the same 5,000-row scrolling list to `bench/counter-gpui` and `bench/counter-rustx` (a second screen).
2. Scroll numbers before/after in `bench/README.md` and `performance.mdx`; layers and `will-change` in `engines.mdx`; blitz-paint change in `vendor/README.md`; `CHANGELOG.md`.

### `2)` Contributor checks

> Green before the pull request.

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/headless.sh`; CI green on the three systems; forks republished in order (vendor/README.md).

## Test acceptance criteria

| Task | Acceptance criteria |
| --- | --- |
| 1 | the docs show before/after scroll fps on CPU and GPU, matching `bench/README.md` |
| 2 | every gate passes locally and in CI |

## Result

Partly done. Docs: `performance.mdx` (scroll, animation and theme-switch
numbers), `CHANGELOG.md`, `vendor/README.md` (the blitz-dom patches; no
blitz-paint change was made because phase 3 was not built). Gates, locally:
`cargo fmt --all --check`, `clippy` on every non-app crate (also
`-p rustx-native --features gpu`) with `-D warnings`, `cargo test` on every
non-app crate (all pass except `rustx-webview`'s
`a_video_from_a_file_url_decodes_plays_without_a_gesture_and_seeks`: this
machine's GStreamer has no H.264/VP9 decoder, `NotSupportedError`; unrelated
to this branch), and `scripts/headless.sh` for all 13 apps (the apps that
declare npm libraries were run with `node_modules` linked from the main
checkout). Not done: the 5,000-row screen in `bench/counter-gpui` and
`bench/counter-rustx` and the GPUI comparison (building GPUI on 7 GB shared
with three other builds, and no hardware GPU for the GPU column); CI on the
three systems (nothing is pushed). The scroll numbers come from
`tests/compositing.rs`.

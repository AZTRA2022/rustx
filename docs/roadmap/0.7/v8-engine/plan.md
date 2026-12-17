---
objective: "A native rustx app built with the js-v8 feature runs its JavaScript on V8 with every test passing as on QuickJS, which stays the default."
status: pending
---

# Plan: Optional V8 JavaScript engine (rustx 0.7, 3 of 5)

Source: rustx 0.7 roadmap, item 3 (conversation of 2026-12-17): feature `js-v8` with rusty_v8, an abstraction over the rquickjs host functions, QuickJS stays the default; measured on Aztra and on the GPUI comparison bench.

## Phases

| #   | Phase                                   | File                         | Depends on |
| --- | --------------------------------------- | ---------------------------- | ---------- |
| 1   | JavaScript benchmarks and a test matrix | [`phase-1.md`](./phase-1.md) | none       |
| 2   | An engine trait over QuickJS            | [`phase-2.md`](./phase-2.md) | 1          |
| 3   | The V8 engine                           | [`phase-3.md`](./phase-3.md) | 2          |
| 4   | WebGL, Web Audio and media on V8        | [`phase-4.md`](./phase-4.md) | 3          |
| 5   | Packaging, numbers, docs and gates      | [`phase-5.md`](./phase-5.md) | 4          |

## External sources

| URL | What it settled |
| --- | --- |
| https://crates.io/crates/v8 | crate `v8` 158.1.0 (2026-12-08), maintained by Deno |
| https://github.com/denoland/rusty_v8#readme | prebuilt static libraries are downloaded at build time; `RUSTY_V8_ARCHIVE` (+ `RUSTY_V8_ARCHIVE_SHA256`) points to a local one for offline builds; `V8_FROM_SOURCE=1` builds from source |
| https://v8.dev/docs | Ignition, Sparkplug, Maglev, TurboFan tiers; startup snapshots; `--jitless` |

## Impact

| Category | Verdict and evidence | Handled in |
| --- | --- | --- |
| runtime | unverified: the prebuilt archive must download in CI on the three systems and in `cargo install rustx-cli` builds of users who enable the feature; offline needs `RUSTY_V8_ARCHIVE` | 3, 5 |
| regression | high: about 100 host functions are written against rquickjs (`js.rs` 44, `webgl.rs` 27, `audio.rs` 20, `media.rs` 11 `Function::new`); covered by rustx-native tests, capture/catalogue/monitor scenarios and `scripts/headless.sh`; phase 1 makes that suite runnable per engine | 1, 2 |
| architecture | the native JavaScript is today `crate::js::Js` holding an rquickjs `Runtime`/`Context`, called from `apply.rs::run_js`; it becomes a `JsEngine` trait with two implementations chosen by feature, `dom.js`, `webgl.js` and `audio.js` unchanged | 2, 3 |
| documentation | `engines.mdx` (choosing an engine, cost), `performance.mdx` (JS numbers), `CHANGELOG.md`, `crates/rustx-native/Cargo.toml` feature docs | 5 |

## Rules

| Rule | Why it applies |
| --- | --- |
| Read official docs and crate sources first (memory: use-official-docs-and-crates) | the V8 embedding API is large and version-specific |
| No JS network fetch in native: network goes through Rust commands | the V8 host must not gain a `fetch` that QuickJS does not have |
| One cargo build at a time, `-j 2` | V8 links a ~40 MB static library |
| No `Co-Authored-By: Claude` in commits | each phase ends in a commit |

## Decisions

| Decision | Why |
| --- | --- |
| QuickJS stays the default; V8 is opt-in | binary +30–40 MB and higher idle memory contradict rustx's lean default; light apps do not need a JIT |
| One trait with value conversion through a small owned `JsValue` enum, not engine handles | the host functions mostly pass strings, numbers and JSON already; a neutral value type keeps them engine-agnostic |

# RustX engineering roadmap (phase 2)

Branch `upgrade/phase1-audit`, December 2026. Source: the findings in
`docs/architecture-audit.md` (IDs refer to that file) and the feature
requests of the project owner.

## Rules of this roadmap

- **Priorities** follow `UPGRADE.md` §16. P0: critical bugs and stability.
  P1: major performance and architecture problems. P2: optimisations and
  compatibility. P3: developer experience and extra features. Urgency, not
  ease, sets the order.
- **Expected gain** quotes a measured number when one exists. Otherwise it
  says "not measured" and names what to measure. No target number here is a
  result.
- **Difficulty**: XS (hours), S (a day or two), M (about a week), L (more).
- **Structural items wait for owner validation.** Items marked
  **[needs owner validation]** change the architecture, a public API or a
  protocol (sub-root re-render, typed op ABI, embedded rust-analyzer, shared
  paint crate, screen recording API, taskbar menu API, `<Viewport3D>`). Do
  not start them before the owner approves the design.
- **Done** items are committed on `upgrade/phase1-audit`. "Done" means
  committed with tests; it does not mean re-measured.

## Status summary

| Pri | ID | Task | State |
|---|---|---|---|
| P0 | C2 | Comment-aware brace skipping in `.rsx` attributes | **done** `aff1eb0` |
| P0 | — | New last list item before the static sibling after the list | **done** `b55d314` |
| P0 | R1 | Keyed-row prefix bug | **done** `136cc4d` |
| P0 | R2 | Quadratic state bookkeeping | **done** `9f27d62` (rows with state: 709 → 7.6 ms at 8k; removing 8k components: 219 → 12 ms) |
| P0 | C1 | Superlinear transpile time | **done** `d2a646f`, then the rest (uncommitted): brace depth, comment spans and component signatures computed once per file; a 2 000-line synthetic page 250.9 → 62.7 ms (release; 4 000 lines 887.5 → 174.8 ms), output byte-identical on the 88 pages of `apps/` |
| P0 | L1 | One transpile per LSP change, off the read loop | **done** `7e44755` (remote-files, debug: open + change 5.9 → 3.1 s; markup completion during a compile 2.9 s → 16 ms) |
| P1 | R4 | Wake on remote writes; remove the 10 Hz floor | **done** `8bb86f0` (wake), tray clicks and shortcut presses wake too, floor 1 s → 10 s safety net (`apps/counter` native, debug, X11, 20 s idle: 80 → 44 voluntary switches) |
| P1 | R5 | Atomic, validated QuickJS bytecode cache | **done** `e193535` |
| P2 | — | `HashMap::get` and match-arm guards read as writes (mnemo, `BUG.md`) | **done** `2a29cda` |
| P1 | R3 | Sub-root re-render and memoisation | **rejected** by the owner 2026-12-30: at most 1.7 ms of an 18.4 ms frame, high risk, props `Clone + 'static` (see §R3) |
| P1 | L2–L7, D1 | LSP bridge and dev watcher | **done** L2+L3 `7fb2739`, L4 `2cff9b8`, L5+L6 `01f6550`, L7 `bc3f45c`, D1 `11897f5` (D1 list not shared through `rustx-compiler`: a test reads the macro's list instead; L4–L6 not tried against a live rust-analyzer) |
| P1 | V1, V11 | View window plan; view `gpu` in CI | **done** V1 `3efe003`, then zoom (and `set_zoom`), background, tint, corner radius applied and a see-through GPU surface (uncommitted; GPU path type-checked only), V11 `d4eb2b3` (local `cargo clippy -p rustx-view --features gpu --all-targets -- -D warnings` clean) |
| P2 | V2, V3, V5, V8 | View engine: editor state, image cache, undo memory, idle wake | **done** `ff52105`, `5eda341`, `70c5c0f`, `79a8c31` |
| P2 | V4 | Incremental restyle / keep `TaffyTree` | **done** (uncommitted): 10 000 rows, one row's text 157.2 → 16.9 ms, a hover 48.4 → 7.6 ms (release, loaded) |
| P1 | N1 | Native engine: one row's text rebuilt every box of a 10 000-row list | **done** (uncommitted, `vendor/blitz-dom` damage): 334.9 → 19.9 ms median (release, loaded); a class change 2.7 → 3.4 ms (noise) |
| P1 | O1 | Orphan jump list wired as `rustx::os::tasks` (Windows) | **done** `962eb79` |
| P1 | B1, B2, B5 | Reproducible benchmark suite | **partly done** `ed1abf0` (6 of 13 scenarios scripted; see `docs/benchmark-methodology.md` §6) |
| P1 | CI | Linux workspace tests, `native-core` clippy | **job added** `1a8d70d`, not run yet |
| P1 | F1 | First frame of a large page: about 1.3 ms of CPU per row (`bench/results/2026-12-30-lean-…`: list1k 1.60 s, list10k 13.2 s, theme 3.03 s, text 3.50 s to the first frame, against 61–68 ms to mount 10k rows in the runtime and 89 ms per later update) | **fixed** 2026-12-31, not committed yet: the font fallback was asked of fontconfig once per text node (`lang="en"` is a locale fontique does not cache); looked up once per script in `crates/rustx-native/src/fonts.rs`. `bench/results/2026-12-31-lean-…`: list1k 1.60 s → 261 ms, list10k 13.2 s → 618 ms, theme 3.03 s → 322 ms, text 3.50 s → 768 ms (the before run was more loaded); same build A/B, Blitz's first resolve: list1k 553 → 48 ms, list10k 6.8 s → 474 ms. Left: text shaping, 35 µs a row |
| P2 | many | See §P2 | open |
| P3 | many | See §P3 | open |
| P2 | — | Window tint and rounded corners from `Config` | **done** `60f937b` |
| feature | F-REC | Screen recording (raw frames) | **done** `6e7e137`: Linux X11 tested; Windows, macOS type-checked; Wayland refused |
| feature | F-MENU | Taskbar/dock icon menu | steps 1–4 **done** `962eb79`, `8d9b55c`, `ad5fd3a`, `8406723`; step 5: badge and progress **done** through LauncherEntry, quicklist **not published** (duplicates the static actions) |
| feature | F-DOC | API documentation with usage | **done** for the facade and its most used items: `51f57c5` (script), `7244881`, `7eaf00e`, `fce699e`, `5eaa16e`, `403f4d4`, `7e9ac13`. Items with an example (`scripts/doc-coverage.py`): rustx 5 → 79, rustx-dom 1 → 54, rustx-runtime 0 → 83, rustx-os 2 → 118 (`///` share: rustx 88 → 91 %, dom 81 → 85 %, runtime 73 → 79 %, os 41 → 42 %). Doctests pass; `cargo doc -D warnings` clean on the four crates. Open: the rest of rustx-os, `#![warn(missing_docs)]`, the `docs` gate |
| feature | F-LSP | Single language server | recommendation |
| feature | F-3D | Native wgpu `<Viewport3D>` | design, needs owner validation |

---

## Done on this branch

### C2 — A brace inside a comment closed an attribute — done `aff1eb0`
- **Problem:** `// }` inside `onClick={…}` ended the attribute; the tag was reported unclosed (glass-notes, `BUG.md`).
- **Cause:** `skip_braces` in `crates/rustx-compiler/src/scan.rs` skipped strings but not comments; block comments did not nest.
- **Change:** `skip_braces` skips line and block comments; block comments nest as in Rust.
- **Tests added:** `tests/scan.rs`, `tests/emit.rs`: blocks, nested closures, `match`, several handlers, strings, raw strings, comments; the emitted Rust is parsed with `syn`.
- **Still to do:** run `cargo test -p rustx-compiler` on the committed tree in CI.

### List item order — done `b55d314`
- **Problem:** a dynamic list followed by a static sibling in the same parent showed its new last item after that sibling (mnemo, `BUG.md`).
- **Cause:** `place()` in `crates/rustx-runtime/src/render.rs` searched for the next node only inside the list's fragment; for a new last item it found none and appended to the parent.
- **Change:** it now climbs out of fragments to find the following node (`following`).
- **Tests added:** `a_new_last_item_of_a_list_goes_before_the_sibling_that_follows_the_list` in `crates/rustx-runtime/src/render.rs`.

### Window tint and rounded corners — done `60f937b`
- **Problem:** a glass window needed a stylesheet on `html`/`body`; a template's `body` background hid the desktop.
- **Change:** `Config::tint(r, g, b, alpha)` and `Config::corner_radius(px)` are painted by the native engine (`crates/rustx-native/src/damage.rs`, `host.rs`). A transparent window forces `html` and `body` transparent in the user-agent sheet (`ua.rs`). Documented in `CHANGELOG.md` and `site/content/docs/the-window/glass-and-zoom.mdx`.
- **Limits:** native engine only; rustx-view ignores it (V1). Not checked on Windows or macOS by this document.

### R1 — Keyed-row prefix bug — done `136cc4d`
- `end_render` compares the first path segment exactly. Test in `crates/rustx-dom/tests/keep.rs`.

### C1 (part) — Bounded name search, shared values read once — done `d2a646f`
- `occurrences` searches within the span; `analyse` reads the page's shared values once.
- Commit message: remote-files 1.77 s → 0.21 s per transpile; generated Rust byte-identical on all 89 pages in `apps/`. Not re-measured here.
- `component_signatures` once per transpile: **done** (kept for the next call on the same text, `promote.rs`). Perf guard: **done** with C6 (`tags_nested_twenty_deep_in_braces_transpile_at_once`). One `LineIndex`: **not done, on purpose** (no measured cost).

### R4 (part) — A remote write wakes the engine — done `8bb86f0`
- `Remote::post` calls a waker installed by the runtime (`host::wake`). Test `a_remote_write_wakes_the_engine_instead_of_waiting_for_its_floor_tick`.
- Audited: task writes, posted jobs, page timers, pictures and remote files, sound, video, window orders announce themselves; tray clicks and shortcut presses now do too (`rustx_os::set_waker`). The floor stays at 10 s for a page that polls on its own in a render or a frame callback, which nothing can announce.

### R5 — Sealed, atomic QuickJS bytecode cache — done `e193535`
- Mark, length and FNV-1a checksum; temp file then rename; refused files are deleted and recompiled. Tests in `js.rs`.
- FNV-1a catches truncation and accidental damage, not tampering. The cache is per user, so this matches the threat model stated in the audit (same privilege).

### mnemo compiler items — done `2a29cda`
- Read methods of the std collections count as `&self`, so `HashMap::get` in a render is no longer refused. The `=>` of a match arm is no longer read as an assignment of the guard's value. Tests in `crates/rustx-compiler/tests/rewrite.rs`.
- Not re-checked: an app type's own `get(&mut self)` named like a read.

---

## P0 — critical bugs and stability

### R1 — Keyed-row prefix bug (done, kept for the record)
- **Problem:** removing row `1` while row `10` exists leaks row `1`'s state, resurrects it if re-added, and prints a false warning.
- **Cause:** `starts_with` on key text in `end_render` (`crates/rustx-dom/src/state.rs:735-750`).
- **Files:** `crates/rustx-dom/src/state.rs`, `crates/rustx-dom/tests/keep.rs` or `children.rs`.
- **Solution:** compare the first key segment exactly (done in `136cc4d`).
- **Difficulty:** S. **Risk:** low.
- **Expected gain:** correctness: `Drop` runs for removed rows.
- **Measurement:** the probe that reproduced it (`Err(...)` from `end_render`, value not dropped).
- **Tests:** rows `1`, `10`; remove `1`; assert `Drop` ran and `end_render()` is `Ok`.

### R2 — Quadratic state bookkeeping — done `9f27d62`
- **Problem:** measured (release probe, loaded machine) 43.6 ms at 1 000 keyed rows, 393 ms at 4 000, 1.31 s at 8 000; removing 8 000 child rows 439 ms.
- **Cause:** `Vec` membership tests over `(Slot, String)` inside loops; two full `CHILD_IDS.retain` per dropped instance.
- **Files:** `crates/rustx-dom/src/state.rs` (`end_render`, `component_at`, `drop_instance`).
- **Solution:** sets beside the ordered vectors; an `IndexSet` for children; reverse maps.
- **Difficulty:** M. **Risk:** medium-low (keep order).
- **Expected gain:** linear scaling; the size of the gain is not measured yet.
- **Measurement:** the same probe at 1k/4k/8k rows, release, median of 10 runs.
- **Tests:** existing rustx-dom suites; an ignored timing test at 10 000 rows.

### C1 — Superlinear transpile time (done)
- **Done:** `shadowed_by_a_let` counted the brace depth from the file's start at every name read; `comments` and `component_signatures` were recomputed per component and per region. Each is now computed once per file text. 2 000-line synthetic page (`tests/transpile.rs`, ignored guard): 250.9 → 62.7 ms, release; 4 000 lines 887.5 → 174.8 ms. Output byte-identical on every `apps/**/*.rsx` (88 pages).
- **Problem:** measured (release, best of 20, loaded machine) 13 ms for 287 lines, 2.9–3.6 s for 1 741 lines.
- **Cause:** unbounded `find_word` in `occurrences`; `shared_of` and `component_signatures` recomputed per component and per region.
- **Files:** `crates/rustx-compiler/src/promote.rs`, `parse.rs`, `transpile.rs`.
- **Solution:** bounded `find_word_in`; hoist `shared_of`; signatures once.
- **Difficulty:** S. **Risk:** low.
- **Expected gain:** hoisting alone measured about 0.4 s of 1.7 s on remote-files; the bounded search is untested.
- **Measurement:** transpile time per page, release, median of 20.
- **Tests:** byte-identical output on every `apps/**/*.rsx`; a 2 000-line synthetic page under 100 ms in release (`--ignored` or criterion).

### L1 — Two transpiles per LSP change, on the read loop
- **Problem:** measured 17.4 s for one debug `didOpen` of remote-files (one transpile); inside an app a change pays two.
- **Cause:** `diagnostics::of` and `shadow::of` each transpile, on the stdin thread.
- **Files:** `crates/rustx-lsp/src/lib.rs:540-543`, `diagnostics.rs`, `shadow.rs`.
- **Solution:** one transpile feeding both; compile on a worker, latest version wins.
- **Difficulty:** S–M. **Risk:** low, then medium for threading.
- **Expected gain:** half the compile work per change; a responsive reader. Not measured.
- **Measurement:** protocol test timing `didOpen` and hover latency during a compile.
- **Tests:** one compile per change (counted through a hook); ordering of version and shadow.

---

## P1 — major performance and architecture

### R4 — Async results wait for a 100 ms floor; idle wakeups — done `8bb86f0` (wake), `a373012` (floor 1 s)
- **Problem:** async results reach the UI up to 100 ms late; the native engine wakes 10 times a second while idle.
- **Cause:** `Remote::post` does not wake the loop (`state.rs:1145-1160`); a thread wakes every `FLOOR` = 100 ms (`rustx-native/src/host.rs:588-593`, `rustx-runtime/src/host.rs:31`).
- **Files:** `crates/rustx-dom/src/state.rs`, `crates/rustx-runtime/src/frame.rs`, `host.rs`, `crates/rustx-native/src/host.rs`.
- **Solution:** a mailbox waker called on empty → non-empty; remove the floor or keep about 1 s during transition.
- **Difficulty:** S–M. **Risk:** low-medium (writers that relied on the floor).
- **Expected gain:** not measured. Remove 0–100 ms per async result and the idle wakeups.
- **Measurement:** `perf stat -e sched:sched_wakeup` and CPU over 60 s idle, before/after; latency from `Remote::set` to frame.
- **Tests:** a remote write from another thread wakes the engine within 1 ms.

### R5 — QuickJS bytecode cache (done, kept for the record)
- **Problem:** a corrupt cache file can crash every start (read, not reproduced).
- **Cause:** plain `fs::write`; `JS_ReadObject` on unchecked bytes (`crates/rustx-native/src/js.rs:431-523`).
- **Solution:** temp + rename; header with magic, versions, length, strong hash; delete and recompile on mismatch.
- **Difficulty:** S. **Risk:** low.
- **Expected gain:** robustness; a hash over 1–3 MB adds an unmeasured, likely sub-millisecond cost.
- **Measurement:** start time with a warm cache, before/after.
- **Tests:** truncated and flipped cache files are rejected and rebuilt.

### R3 — Sub-root re-render and memoisation [rejected by the owner, 2026-12-30]
- **Problem:** every state change re-renders and diffs the whole root.
- **Cause:** `render_dirty` maps each dirty instance to its root (`crates/rustx-runtime/src/render.rs:262-266`).
- **Files:** `crates/rustx-runtime/src/render.rs`, `crates/rustx-dom/src/state.rs`, `diff.rs`, `crates/rustx-compiler/src/emit.rs` (memo).
- **Solution:** re-render the dirty component's subtree using recorded path ranges; compiler-generated memo for `PartialEq` props; skip `ReplaceHandlers` for the same closure.
- **Difficulty:** L. **Risk:** high (identity, effect order, keyed state). Behind a feature flag.
- **Expected gain:** measured 2026-12-29, then **deferred**: on `apps/agent-manager`'s agent page (debug build, headless, `RUSTX_FRAME_LOG=1`, `bench 30` on the 7d toggle), the whole-root render and diff costs 1.7 ms (p90 1.74 ms, max 5.1 ms) of an 18.4 ms median frame whose paint is 10.7 ms. Sub-root rendering would save at most that 1.7 ms, at high risk (props would have to become `Clone + 'static`, emitted code changes). Worth it only for pages in the thousands of components (R2 probe: 21 ms for 8 000); paint (V-series, damage) is the bigger lever.
- **Measurement:** `renders()` and patch counts for a leaf click on the 9 000-node fixture; frame time with `RUSTX_FRAME_LOG=1`.
- **Tests:** full rustx-dom/runtime suites with the flag on and off; app scenarios.

### LSP bridge — L2, L3, L4, L5, L6, L7
Order: L6, L4, L5, L7, L3, L2 (small and safe first; L2 is a rewrite).

| ID | Problem | Files | Solution | Diff. | Risk | Gain (measured or not) | Test |
|---|---|---|---|---|---|---|---|
| L6 | second dependency build per app | `crate_for_pages.rs:54-72`, `downstream.rs:364-367` | shared `cargo.targetDir` | S | low | about 0.9 GB per app measured (908/906 MB) | two apps, one new target dir |
| L4 | empty client capabilities | `downstream.rs:369-376` | forward filtered capabilities | S | medium | auto-import and markdown hovers on; not measured | capabilities forwarded (protocol test) |
| L5 | LSP writes the build's include files | `shadow.rs:41-70`, `build.rs:285-287` | separate `target/rustx-editor/` root | S–M | low-medium | no rebuild after editing; not measured | `cargo build -v` says `Fresh` |
| L7 | editor manifest loses deps | `crate_for_pages.rs:80-125` | `cargo metadata` or `toml_edit` | S–M | low | types resolve in pages | manifests with target, table, workspace deps |
| L3 | rust-analyzer diagnostics dropped | `downstream.rs:246`, `lib.rs:540-541` | route and map shadow diagnostics | M | medium | Rust errors in the editor | canned `publishDiagnostics` mapped to `.rsx` |
| L2 | 15 s blocking, no cancel | `downstream.rs`, `lib.rs:508,768-836` | async dispatcher, forward cancel | M | medium | no head-of-line blocking; not measured | 10 s fake downstream; `didChange` publishes within 100 ms |

### D1 — `rustx dev` watches less than the build reads
- **Files:** `crates/rustx-cli/src/dev.rs:58-66`, `crates/rustx-macros/src/lib.rs:723-728`.
- **Solution:** one shared list of roots (`components/`, `lib/`, `Cargo.toml`) and extensions (`.mjs`).
- **Difficulty:** S. **Risk:** low. **Gain:** no stale UI in dev.
- **Tests:** dev roots ⊇ macro inputs.

### V1 — rustx-view honours the window plan
- **Files:** `crates/rustx-view/src/lib.rs:1759-1765`; source to share: `crates/rustx-native/src/host.rs:106-243`, `window.rs:94-115`.
- **Solution:** a winit-only helper shared by both engines (placement, remembered position, icon; later tint and corner radius).
- **Difficulty:** M. **Risk:** low. **Gain:** same behaviour across engines.
- **Tests:** headless attribute test; `apps/counter --features view` with `min_size`.

### V11 and CI coverage
- **Problem:** rustx-view `gpu` never built; no Linux/macOS `cargo test --workspace`; `native-core` not clippy-clean (9 dead-code warnings); GPU paths never render.
- **Files:** `.github/workflows/ci.yml`, `crates/rustx-native/src/apply.rs`, `events.rs`, `text.rs` (`#[cfg(feature = "js")]`).
- **Solution:** add `cargo check -p rustx-view --features gpu`; `cargo clippy -p rustx-native --no-default-features -- -D warnings`; a Linux `cargo test --workspace --exclude video-editor` (or with GStreamer installed); app scenario tests on Linux.
- **Difficulty:** S. **Risk:** none. **Gain:** coverage.
- **Tests:** the jobs themselves.

### O1 — Orphan jump-list module — done `962eb79`
Wired as `rustx::os::tasks` (F-MENU step 1, Windows part of step 1): `pub mod tasks;`, the four `windows` features, an `Unsupported` stand-in on macOS, Linux and other systems. `cargo check -p rustx-os --target x86_64-pc-windows-gnu` passes; `cargo test -p rustx-os` 262 passed. Not run on Windows.

### B1, B2, B5 — Reproducible benchmark suite
See `docs/benchmark-methodology.md`. Difficulty M. Risk none. Gain: numbers that can be defended.

**Partly done** `ed1abf0`: `bench/run.sh` and `bench/scenarios/` cover scenarios 1, 2, 3, 4, 9, 11 (`native-core` only); one loaded run of the counter in `bench/results/`. Still to do: resize, cold start, GPU and view configurations, compositor CPU, the CI regression subset, the other seven scenarios.

---

### F1 — First frame of a large page — fixed 2026-12-31 (not committed)
- **Profiled** with Blitz's `log-phase-times` and stack samples (`gdb`, no `perf` here): 99 % of the first resolve was `resolve_deferred_tasks` (inline layout), and inside it fontique's `fallback_families` calling `FcFontMatch` for every text node.
- **Cause:** fontique caches a script's fallback only for the locales it tracks (`canonical_locale`: Arabic, Bengali, Devanagari, Ethiopic, Han, Hebrew, Tibetan variants). `<html lang="en">` makes `(Latn, en)` untracked, so it was never stored and fontconfig was asked again for each text node. An untracked key reads the script's default entry when there is one.
- **Change:** `fonts::system()` builds the system font context as Blitz did, and looks up the default fallback of `Latn`, `Zyyy`, `Zinh`, `Cyrl`, `Grek` once.
- **Measured:** see the status row; `site/content/docs/getting-started/performance.mdx` has the tables.
- **Other scripts (2026-12-31, uncommitted):** 32 more scripts (Han, kana, Hangul, Arabic, Hebrew, Indic, Thai…) are looked up on a thread of their own when the window opens, in a shared collection. 2,000 rows of Japanese under `lang="en"`, release, i3: 4.6 s → 0.24 s to the first frame (Latin: 0.34–0.44 s). A script in neither list still pays per node.
- **Still to do:** text shaping is now the first-frame cost (35 µs a short row).

## P2 — optimisation and compatibility

| ID | Problem | Files | Solution | Diff. | Risk | Gain | Measurement / tests |
|---|---|---|---|---|---|---|---|
| R6 | a thread per JS timer deadline | `crates/rustx-native/src/js.rs:135-150` | one timer thread or `ControlFlow::WaitUntil` | S | low | **done** `5e79590`: 720 → 7 thread creations in ~11 s | `perf trace -e clone` on an rAF page; `tests/js.rs` |
| R7 | no stop/prevent/capture for `.rsx` — **done**: stop `90acf72`; prevent and capture (handlers run inside Blitz's dispatch, before the default action; bursts cannot be prevented) | `events.rs:49-76`, `element.rs:345-385`, `mount.rs:254-279` | run handlers in chain order with stop/prevent flags; capture names | M | medium | enables common UI patterns | nested listeners, stop, prevent Enter in textarea |
| R8 | re-entrancy panics | `crates/rustx-dom/src/state.rs:376-391,577-583,293-310` | release borrow before building | S | low | **done** `63c827e` | the two probe cases as tests |
| R9 | JSON as in-process ABI — **done**: typed `rustx_runtime::Op` read by the native and view engines, JSON kept for the page's script | `rustx-runtime/src/op.rs`, `dom.rs`, `rustx-native/src/apply.rs`, `host.rs` | typed `Op` enum; JSON only for the script | M–L | medium | 10,000 rows mounted, release, 3 runs: 76–82 → 61–68 ms (a JSON-only probe had bounded the JSON share at 23–44 %) | `tests/ops_cost.rs` (ignored, by hand); `op.rs` round-trip test |
| R10 | `localStorage` writes per `setItem` | `js/dom.js:492-495`, `js.rs:1342-1346` | debounced flush, flush on close | S | low | **done** `f2e8716`: 2003 → 3 syscalls for 1000 `setItem` | one write per window; reopen test |
| R11 | panics in frame/paint end the app | `crates/rustx-native/src/host.rs:279-297,342-450` | `catch_unwind`, `shut_down` after N failures | S | low | **done** `54f0c7b` | clean exit | headless panicking host function |
| R12 | JS colour scheme stale; blocking `gsettings` | `js.rs:57-88,1357-1359` | read Blitz viewport scheme; notify `matchMedia` | S | low | **done** `495ce8f` | consistent theme | headless scheme toggle |
| C3 | one error per compile | `transpile.rs:96-129` | parse recovery, `Vec<CompileError>` | M | medium | **done** `de3fa9e` (one per region; scan errors stay single) | fewer edit loops | two mistakes, two diagnostics |
| C4 | every page recompiled per build | `crates/rustx-macros/src/lib.rs:88-110,396-466` | per-page hash cache | M | low-medium | **done** (uncommitted): a `.rsx.key` beside each output (compiler source, declared mutating methods, page); the 88 pages of `apps/`, release: cold 724.4 ms, unchanged 69.0 ms. Before: touch one page of remote-files, uncontended: 5.6 s total, the remote-files unit 5.19 s, page compilation ≈ 0.21 s of it (C1 numbers); a cache would save < 0.5 s | time `cargo build` after touching one page |
| C5 | compiler unoptimised in monorepo | root `Cargo.toml:37-38` | opt-level override | XS | none | **done** `7e55e02` (opt-level 1): `pages` test, same machine, load 7–9 on 4 cores: opt 0 34 s CPU (29–42 s wall), opt 1 15 s (13–15 s), opt 2 12 s (11–12 s) but rebuild 45 s vs 29 s | time the `pages` test |
| A1 | view CSS warnings for every engine | `rustx-macros/src/lib.rs:538`, `rustx-compiler/src/css.rs:538` | report only with `view` | S | low | **done** `bc7b3ab` | clean CI diagnostics count | `native-core` build prints none |
| V2 | rich-editor state in reused slots | `rustx-view/src/lib.rs:318-342` | free the entry | XS | very low | **done** `ff52105` | remount editor, `undo()` no-op (test) |
| V3 | image cache unbounded | `rustx-view/src/view.rs:485-498` | LRU, invalidation, async decode | M | low | **done** `5eda341`: 256 MiB cap on images the last layout did not use; size+mtime invalidation; decode now on a worker thread (uncommitted), `data:` and `http(s):` sources read | 200 images under the cap (test) |
| V4 | full restyle/new `TaffyTree` per change | `view.rs:504-604` | chain restyle; keep tree, `mark_dirty` | M–L | medium | **done** (uncommitted): change stamps on the tree, restyle of the changed nodes and what their style feeds (siblings `+`/`~` and `:focus-within` restyle all), the Taffy tree kept, unchanged subtrees reused. 10 000 rows, release, loaded: one row's text 157.2 → 16.9 ms, a hover 48.4 → 7.6 ms, first layout 634.7 / 709.0 ms (noise). A differential test checks every box against a fresh layout | 10 000-node hover bench |
| V5 | undo holds 500 document copies | `rustx-ui/src/editor.rs:409-418` | inverse ops, byte cap | M | medium | **done** `70c5c0f`: touched-range snapshots, 500 steps / 64 MiB; 1 000 edits of an 882 000-byte doc hold 828 000 bytes (was ~441 MB, computed) | memory under k × doc for 1 000 edits (test) |
| V8 | view idle wake every 16 ms | `rustx-view/src/lib.rs:1946-1951` | deadline-driven loop (with R4) | M | medium | **done** `79a8c31`: `apps/counter` view, debug, X11, 20 s idle, voluntary context switches 2 502 / 2 547 → 94 / 80 | `/proc/*/task/*/status` voluntary switches, idle |
| O2 (**done** `4ade2de`) | Linux clipboard can freeze the UI | `rustx-os/src/linux/clipboard.rs:106-134` | timeout, kill and wait | S | low | no freeze | fake `xclip` sleeping 10 s |
| O3 (**done** `0b326ca`) | tray lost on panel restart | `rustx-os/src/linux/tray.rs:360-368` | re-register on `NameOwnerChanged` | S | low | robustness | fake watcher restart |
| O4 (**done** `dd6477f`, headers only; no table generated from `AVAILABLE`) | platform docs misstate support | `rustx-os/src/lib.rs:25-46` and headers | rewrite; generate from `AVAILABLE` | S | none | correct docs | review |
| A2 | README false dependency claims | `README.md:194-201` | correct | XS | none | accuracy | **done** `eb3211c` |
| A3 | three.js test passes without WebGL | `apps/nemo-design/tests/app.rs:29` | fail when WebGL should exist; pixel check | S | none | real evidence | **done** `fbcba88`, run: WebGL available, 180 colours read back, check passes; with the canvas cleared before the read (local experiment) 1 colour, so it fails. The test itself still fails earlier: the scenario never reports `done` in 150 s (`robot_after_undo=false`, `playing=false`) after `THREE.GLTFLoader: Couldn't load texture blob:rustx://app/…` |
| A4 | headless scripts assert nothing | `apps/*/headless.txt` | `expect`/`count` steps; scripts for 5 apps | S per app | none | real evidence | **done** `a52023b`, `8feb7b3`: all but video-editor (not built here: no GStreamer dev package); new scripts for agenda, camera-demo, nemo-design. Not written: glass-notes (owner's page in progress). remote-files: **done** (a headless run serves 127.0.0.1 only and announces nothing). Framework gaps left out with a comment: checkbox click does not reach `onChange` (multitask-hub); `blob:` texture in GLTFLoader (nemo-design monkey); `secret::store` not refused headless (vault-storage) |

---

## P3 — developer experience and smaller items

- **C6** memoised `pieces::expanded` — **done**: each piece expanded once; 12 levels of tags in braces 58 → 2.5 ms, output byte-identical on 98 pages. **C7** CRLF-correct `as_written` — **done** (test `an_error_in_a_file_saved_with_crlf_points_at_what_was_written`); one `LineIndex` — not done, on purpose.
- **L8** lazy trace formatting and no copy buffer (`downstream.rs:317-331`) — **done**: the trace is built only when `RUSTX_LSP_TRACE` is set, the kept copy is written without a temporary. **L9** `serde_json` + `lsp-types` — **not done, on purpose**: the crate's own JSON reader covers what it reads; two dependencies for no measured gain.
- **R13** `mark_dirty` set (**done**, with the store's readers: 8,000 readers, write + `take_dirty` 26.9 → 7.5 ms, unmount 41.3 → 7.8 ms); remove the leftover frame callback (`crates/rustx/src/lib.rs` `mount_when_ready`; **kept**: one `Cell` read per frame, and removing it needs a new public `on_frame` variant); cap tokio workers (**kept**: worker stacks are virtual memory, and a cap slows applications that do real async work; not measured); bound the `Remote` mailbox (**kept**: jobs are closures that cannot be merged, so a bound means losing or blocking writes, and `frame.rs` documents that every write lands); LIS in `compare_keyed` (**done**: 1,000 rows, one dragged to the end, 999 → 1 patch, 49.6 → 2.7 ms).
- **R14** audio test deadline 30 s or skip in CI (`crates/rustx-native/tests/audio.rs:24-40`) — **done**: 30 s.
- Native small items: cache `RUSTX_JS_PROFILE` (**done**); no per-node `String` in `Collect::handle_event` (**done**: one key per event); save placement on programmatic close (**done**: `window::shut()` keeps the place); re-entrancy flag on `DOC` (**done**: the pointer is taken out while a host function uses it); measure `M_ARENA_MAX=1` (**measured**, headless release, 10,000 rows, load 5, 3 runs each: 1.07 vs 1.03 s, peak RSS 145 MB both, frame median in the noise: kept).
- **V6** resize by dimensions — **done**, CPU path too (a turned window was repainted with rows of the old width; test). **V7** one panic-hook wrapper — **done**: `rustx_runtime::panics::quietly`, quiet on its own thread only. **V9** `HostError` instead of `expect` — **done**. **V10** shared paint crate for `damage.rs`/`window.rs` **[needs owner validation]**. IME cursor area — **done** (the field's box).
- **O5** Center/SkipTaskbar/Print (**all done**: Print paints the page to a PNG and opens `rustx_os::print::dialog`, both engines). **O6** `SetWindowSubclass` — **done** (type-checked for Windows). **O7** one `.desktop` writer (needed by F-MENU) — done in `rustx-os` `8d9b55c`; the two `rustx-cli` writers (`resources.rs`, `installer.rs`) now use `rustx_os::desktop_entry` too (**done**). **O8** MF guard — **done** (type-checked).
- `clippy::undocumented_unsafe_blocks` in `rustx-os` — **done**: 99 blocks and 4 `unsafe impl` without a `SAFETY` comment → 0 (370 blocks), the lint is on in `lib.rs` (clean on Linux, Windows and macOS targets).
- Docs: `compatibility.mdx` re-measured on the native engine (**done**: 21 tests of `apps/zoo` and `apps/hybrid` pass); Convex comment in `crates/rustx-cli/src/new.rs:271`; move `docs/superpowers/`; stale `hybrid` copy ("V8"; **done**: now "QuickJS").

---

## Feature items requested by the owner

### F-REC — Multi-platform screen recording — done `6e7e137`
- **State:** `rustx::os::record` (`record.rs`, `{linux,windows,macos}/record.rs`, refusal in `other/mod.rs`). Own `record::Frame` (BGRA `Arc<Vec<u8>>`) rather than `camera::Frame`, which is RGBA/JPEG. No `window`/`cursor` fields yet. Linux X11 tested: 9–11 frames in 1 s at 10 fps (1366×768, MIT-SHM). Windows (Desktop Duplication, primary monitor only) and macOS (`CGDisplayStream`, not ScreenCaptureKit) type-checked only. Wayland refused (no `pipewire` crate).
- **Problem:** no recording exists. `crates/rustx-os/src/capture.rs:10-13` says so; no Desktop Duplication, ScreenCaptureKit, ScreenCast or PipeWire code in `crates/`.
- **Scope rule:** rustx delivers raw frames; encoding is the app's choice (`openh264`, `rav1e`, an `ffmpeg` pipe).
- **API (mirrors `camera::Camera`, `camera/mod.rs:244-430`):**
  ```rust
  pub struct Request { pub area: Option<Area>, pub window: Option<Pane>, pub fps: u32, pub cursor: bool }
  pub fn start(r: Request) -> Result<Recording, OsError>;
  impl Recording {
      pub fn frame(&self, t: Duration) -> Result<Frame, OsError>;
      pub fn latest(&self) -> Option<Frame>;
      pub fn stop(self);
  }
  // Frame reuses camera::Frame (BGRA/RGBA + timestamp).
  ```
- **Files:** `crates/rustx-os/src/record.rs` (API), `windows/record.rs`, `linux/record.rs`, `macos/record.rs`, `other/mod.rs` (refusing).
- **Per platform:**
  - Windows: `IDXGIOutputDuplication` → staging `ID3D11Texture2D` → `Map`. Needs `windows` features `Win32_Graphics_Dxgi`, `Win32_Graphics_Dxgi_Common`, `Win32_Graphics_Direct3D`, `Win32_Graphics_Direct3D11`. Window capture (`Windows.Graphics.Capture`) later. Fallback: the GDI `BitBlt` path in a timer loop (`windows/capture.rs:162-193`).
  - Linux X11: reuse the MIT-SHM connection and segment of `linux/capture.rs` in a thread; optional XFixes cursor. No new crate.
  - Linux Wayland: `org.freedesktop.portal.ScreenCast` via the optional `zbus`; frames through an optional `pipewire` crate behind `screen-record-wayland`. Refuse in a sentence when the feature is off.
  - macOS: `SCShareableContent` + `SCStream` with an output delegate built like `macos/tray.rs:135`; macOS 12.3+; Screen Recording permission prompt. Unverified until run on a Mac.
  - System audio: out of v1.
- **Difficulty:** M–L. **Risk:** medium (new unsafe in D3D11 and Objective-C paths).
- **Expected gain:** a new capability.
- **Measurement:** delivered fps and frame latency at 1080p per platform.
- **Tests:** Linux X11: 1 s at 10 fps gives ≥ 5 frames of screen size (skip without `$DISPLAY`); Windows CI: one Desktop Duplication frame; macOS manual.

### F-MENU — Taskbar/dock icon context menu [steps 1–4 done: `962eb79`, `8d9b55c`, `ad5fd3a`, `8406723`; step 5 closed by decision]
- **State:** step 2 `8d9b55c`: `tasks::app_id` (process AUMID + `SetAppID`), `RPC_E_CHANGED_MODE` tolerated and COM balanced; type-checked. The installer still stamps no AUMID on its shortcut. Step 3 `ad5fd3a`: Dock menu, type-checked for `x86_64-apple-darwin`. Step 4 `8d9b55c`, `8406723`: `desktop_entry.rs` + `linux/tasks.rs`, tested with `desktop-file-validate`. Step 5 not done.
- **Problem:** the Windows jump list exists (`crates/rustx-os/src/tasks.rs`, `windows/tasks.rs`, 4 tests) but is never compiled (O1). No macOS dock menu, no Linux `.desktop` actions.
- **Model kept:** each action relaunches the program with arguments; the running copy receives them through `instance` (`tasks.rs:11-21`).
- **Steps:**
  1. Wire: `pub mod tasks;` in `lib.rs`, `windows/mod.rs`, `linux/mod.rs`, `macos/mod.rs`; a refusing module in `other/mod.rs`; add `Win32_Storage_EnhancedStorage`; expose `rustx::tasks::offer(&[Task])`.
  2. Windows: existing code, plus `SetCurrentProcessExplicitAppUserModelID` with the installer's AUMID; tolerate `RPC_E_CHANGED_MODE` from `CoInitializeEx`.
  3. macOS: add `applicationDockMenu:` to the winit-owned app delegate at run time (`class_addMethod`), on the main thread (`macos/appkit.rs:103`); items target a small Objective-C class (pattern `macos/menu.rs:73`) that forwards to the single-instance socket. Unverified until run on a Mac.
  4. Linux static: `[Desktop Action …]` groups written by one shared `desktop_entry(about, tasks)` in `rustx-os` (replaces the three writers, O7); `linux/tasks.rs::offer` rewrites a per-user `.desktop` and refuses otherwise.
  5. Linux dynamic (optional, `tray` feature): `com.canonical.Unity.LauncherEntry` with a dbusmenu quicklist; also gives badge and progress (`linux/attention.rs:24-35`). **Closed, not done on purpose**: badge and progress are published (`linux/launcher.rs`); the quicklist is not, because the `[Desktop Action]` groups of step 4 fill the same menu and docks that read both list every action twice.
- **Difficulty:** S (Windows), M (Linux), M (macOS). **Risk:** low on Windows; medium on macOS (method injection into a winit class).
- **Tests:** `cargo check -p rustx-os --target x86_64-pc-windows-msvc`; `cargo test -p rustx-os tasks`; Windows CI calls `offer`; Linux unit test on generated `.desktop` text (`desktop-file-validate` when present); macOS manual.

### F-DOC — rustx API documentation with usage
- **State (2026-12-30):** facade examples 5 → 79 (`51f57c5` and following, doctests pass); `scripts/doc-coverage.py` reproduces the count; `#![warn(missing_docs)]` on `rustx-app` and `rustx-native` (`145166e`), enforced by the `docs` and `clippy` gates (`-D warnings`). Still missing docs (rustc count, `-W missing_docs`): rustx-view 156, rustx-runtime 92, rustx-dom 65, rustx-os 54, rustx-cli 45, rustx-compiler 41, rustx-lsp 41, rustx-ui 37. Some rustx-os docs are in French.
- **Problem:** usage examples in rustdoc are almost absent: about 9 in about 1 700 public items. Documented share per crate (heuristic count of `///` on `pub` items):

  | crate | pub items | with `///` | with an example |
  |---|---|---|---|
  | rustx (facade) | 88 | 84 (95%) | 4 |
  | rustx-cli | 68 | 66 (97%) | 0 |
  | rustx-compiler | 114 | 107 (93%) | 1 |
  | rustx-dom | 146 | 126 (86%) | 1 |
  | rustx-lsp | 112 | 103 (91%) | 0 |
  | rustx-macros | 2 | 2 | 1 |
  | rustx-native | 49 | 38 (77%) | 0 |
  | rustx-os | 761 | 367 (48%) | 2 |
  | rustx-runtime | 219 | 181 (82%) | 0 |
  | rustx-ui | 42 | 29 (69%) | 0 |
  | rustx-view | 114 | 75 (65%) | 0 |

- **Cause:** usage lives in site guides; no `#![warn(missing_docs)]`; `cargo doc` in CI does not deny missing docs; site `.mdx` examples are not compile-checked.
- **Files:** `crates/rustx/src/lib.rs` first, then the items re-exported from `rustx-os` (`rustx::os::*`), `rustx-dom` (`State`, `Element`, `Event`), `rustx-runtime` (window, task); `site/content/docs/reference/index.mdx`.
- **Solution:** an example per public facade item (doctests compile-checked); `#![warn(missing_docs)]` per crate as each reaches 100%; `RUSTDOCFLAGS=-D warnings` in the `docs` gate once clean; link `reference/index.mdx` to the generated rustdoc; add a `documentation` key to `rustx-app`.
- **Difficulty:** M (facade), L (`rustx-os`). **Risk:** none.
- **Measurement:** re-run the coverage count. The audit's script lived in a temporary scratch directory; add an equivalent to `scripts/` so the numbers can be reproduced.
- **Tests:** doctests; `cargo doc` with warnings denied.

### F-LSP — Single language server, rust-analyzer reuse
- **Today:** `rustx-lsp` is a proxy with its own rust-analyzer. In VS Code that is two rust-analyzer processes and a second dependency build per app (L6).
- **Options evaluated:** (A) fork rust-analyzer — rejected: months of work, then permanent rebasing. (B) embed `ra_ap_ide` and related crates — credible: in-memory shadows (fixes L5), real cancellation, direct diagnostics (fixes L3), one process; costs: unstable weekly API, larger binary, about 1.5–3k lines of LSP glue, proc-macro server from the sysroot. (C) VS Code request forwarding to the user's rust-analyzer — one analysis, VS Code only. (D) keep and fix the proxy.
- **Recommendation:**
  1. Now: D. Fix C1, L1, L2, L3, L4, L5, L6, L7 in that order. Measure completion and hover p95 after each.
  2. In parallel, a 2-week time-boxed spike of B behind a cargo feature `embedded-ra` (hover, completion, diagnostics only). **[needs owner validation]** Go if completion p95 < 150 ms on remote-files, RSS ≤ 1.2× a standalone rust-analyzer, and a pinned `ra_ap` bump costs under one day per month. Otherwise stay on D.
  3. Do not fork rust-analyzer.
  4. Optional: C as a VS Code-only mode that disables the proxy's own rust-analyzer when the RA extension is present.
- **Measurement:** completion/hover p50/p95 on remote-files; RSS of all language-server processes; disk under `target/`.

### F-DRAG — Drag files, text or a link out of the window — done `f46d4c5`, `8553371`
Asked by the owner on 2026-12-30. `rustx::drag::start(Drag::files|text|url)` from a handler while a button is held. X11: XDND v5 source, tested (`drag_x11`, 6 runs) and dropped into a real GTK3 window. Windows `SHDoDragDrop`, macOS `beginDraggingSessionWithItems`: type-checked. Native Wayland: refused with an `Err` (works under XWayland). remote-files drags a local file out of its list. Open: no cursor change on X11, HTML `draggable` does not leave the window.

### F-GLASS — iOS-style glass window — done `8003a51`
Asked by the owner on 2026-12-30. `Config::glass()`: blur behind, tint, 22 px corners, an engine-painted sheen under the page and rim over it; `NSGlassEffectView` on macOS 26+ (type-checked). Tested by a pixel test and a real X11 window. Refraction is not drawn (the engine does not see the desktop).

### F-3D — Native wgpu 3D surface `<Viewport3D>` [validated; on branch `feat/viewport3d`, steps 0–4 done]
- **Goal:** an app draws 3D with its own wgpu code into a texture that the engine composites into the page with no copy (GPU renderer), and with a CPU readback on the CPU renderer.
- **Contract:** wgpu 30 (the workspace lock has `wgpu 30.0.2`); textures `Rgba8Unorm` with `COPY_SRC` usage; colours unpremultiplied.
- **Own branch.** Estimate: about 1.5–2 weeks in `rustx-native`, plus about 1 week in `rustx-view`. An estimate, not a measurement.
- **Steps:**
  0. **Spike.** Confirm that an anyrender recorded `Scene` (anyrender 0.16) keeps resource-id image brushes through `replay`. If it does not, the zero-copy design needs another path; stop and report.
  1. **Engine plumbing.** Enable Blitz `custom-widget` (the feature exists in `vendor/blitz-dom`, `blitz-paint`, `blitz-shell`). Delegate the `LeanRenderer` `RenderContext` to `Gpu`. Fix the same-scene skip in `Gpu::draw` (`crates/rustx-native/src/render.rs:434`): it returns early when the recorded scene is unchanged, which would freeze a 3D view whose texture changes. Tie `Widget::requires_redraw` to the frame loop.
  2. **Public API.** Expose the `device` and `queue`. Declare required wgpu features and limits before the window opens. `register`/`unregister` a texture. A per-frame callback with size and scale. Continuous redraw while a viewport is visible.
  3. **Input.** Forward events through `Widget::handle_event`, in element-local coordinates.
  4. **`.rsx` and fallback.** A `<Viewport3D>` element. A first-class CPU readback fallback modelled on the WebGL present path in `crates/rustx-native/src/webgl.rs`, so CPU-rendered windows show the frame too.
- **Risk:** medium-high: touches the paint loop, vendored Blitz features, and the GPU frame pacing. Step 1 changes `Gpu::draw` for every GPU app.
- **Expected gain:** a native alternative to three.js through WebGL. Not measured.
- **Measurement:** frame time p50/p95/p99 of a spinning-cube scene on the GPU path and on the CPU fallback; idle CPU with a hidden viewport (must not redraw).
- **Tests:** a headless test that registers a texture and reads back a known colour; a test that an unchanged page with a viewport still redraws; a test that unregistering releases the texture; CI build of the feature (render needs a GPU runner, which CI does not have today).

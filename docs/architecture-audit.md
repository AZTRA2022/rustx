# RustX architecture audit (phase 1)

Branch `upgrade/phase1-audit`, workspace version 0.7.2 when the audit was
made, December 2026 (the workspace is now 0.9.0). Findings fixed since are
tracked in `docs/performance-roadmap.md` and `docs/production-readiness.md`,
not here: R3 was rejected by the owner, R9 is done (typed `Op`, 0.9.0).
This is the phase-1 report that `UPGRADE.md` §16 asks for. It merges four
audit reports (compiler and editor tooling; DOM, runtime and native engine;
view engine and OS layer; apps, benchmarks, docs and CI). Every finding
below names its file and line. Nothing here was fixed by the audit itself,
except where a finding is marked **done** with its commit.

## How to read this report

- **Baseline.** The audits read HEAD `e40e169`. Eight commits landed on
  this branch since: `aff1eb0`, `b55d314`, `60f937b`, `136cc4d`,
  `2a29cda`, `d2a646f`, `e193535`, `8bb86f0`. Findings they close or
  narrow carry a **Status** line. Numbers quoted from those commit messages
  were not re-measured for this report. Line numbers in
  `crates/rustx-native/src/host.rs`, `damage.rs`, `ua.rs` and
  `crates/rustx-runtime/src/render.rs` can be off by a few lines because of
  those commits.
- **Measurement conditions.** Other agents ran builds and tests on the same
  4-core machine during the audit. Load average was 8–11. The disk filled
  to 100% twice. Absolute timings are therefore upper bounds. Each number
  below states its build profile and run count.
- **Verified vs read.** "Reproduced" means a probe or test showed the
  behaviour. "Read" means the behaviour was deduced from the code only.
- **Priorities.** P0: critical bug or stability problem. P1: major
  performance or architecture problem. P2: optimisation or compatibility.
  P3: developer experience or extra feature. These follow `UPGRADE.md` §16.

---

## 1. Current architecture

### 1.1 Crates

| Crate (package) | Role |
|---|---|
| `rustx-compiler` | `.rsx` to Rust: scan, parse, state promotion, emit, position map, CSS report, esbuild bundling |
| `rustx-macros` (`rustx-macro`) | `#[rustx::main]`: stages `app/`, compiles every page, writes `target/rustx-pages/`, bundles npm components |
| `rustx-dom` | `Element` tree, `diff`, component identity, `State<T>`, keyed state, effects, `Remote` mailboxes |
| `rustx-runtime` | mount, re-render, patches to DOM commands (JSON ops), frame tick, tokio runtime, window plan |
| `rustx-native` | the Blitz engine: applies ops to Blitz, Stylo, Taffy, paint (vello_cpu + softbuffer, or Vello on wgpu), events, QuickJS, WebGL, audio |
| `rustx-view` | the experimental engine: its own tree, CSS cascade, Taffy, Parley, vello_cpu / Vello; no Blitz, Stylo or JS |
| `rustx-ui` | rich-text editor model used by `<rx-editor>` in rustx-view |
| `rustx-os` | platform services: windows, tray, shortcuts, clipboard, dialogs, capture, camera, microphone, notifications, install |
| `rustx-cli` | `rustx new`, `dev`, `build`, `package` |
| `rustx-lsp` | language server: a proxy that compiles `.rsx` and forwards Rust questions to its own rust-analyzer |
| `rustx` (`rustx-app`) | the facade apps depend on; selects the engine by feature |
| `editors/vscode` | VS Code extension |

Vendored forks live in `vendor/` (Blitz, anyrender, softbuffer, Taffy) with
documented patches.

### 1.2 One frame, in short

`.rsx` → `rustx-compiler` → generated Rust (built by `#[rustx::main]`) →
components return a `rustx_dom::Element` tree → `diff` against the mounted
tree → patches → JSON DOM commands → engine. The native engine applies the
commands to Blitz, restyles with Stylo, lays out with Taffy and paints only
damaged rectangles on the CPU, or the whole frame on the GPU. The full path
is in `docs/runtime-architecture.md`.

### 1.3 The three engines

The facade `crates/rustx/Cargo.toml` selects the engine.

| | `native-core` (default) | `native` | `view` |
|---|---|---|---|
| Definition | `["dep:rustx-native"]`, no rustx-native features | `["native-core", "js", "webgl", "audio"]` | `rustx-view` instead of `rustx-native` |
| Rendering | Blitz + Stylo + Taffy; vello_cpu + softbuffer, or Vello/wgpu with `gpu` | same | own tree, hand-written CSS cascade, Taffy, Parley; vello_cpu + softbuffer, or Vello/wgpu with `gpu` |
| Extra crates | — | `rquickjs` (QuickJS-NG, C), `glow`, `khronos-egl` (EGL loaded at run time), `web-audio-api` + `cpal` (ALSA headers on Linux) | no Blitz, Stylo or JS |
| Dependency count | **395** | **490** | not measured with the same command |
| QuickJS | not linked (`cargo tree -i rquickjs` matches nothing) | linked; started lazily (see below) | none, by design |
| npm components | refused at compile time (`__requires_js!`, `crates/rustx/src/lib.rs:496-512`) | allowed | refused |
| Binary size (published bench, counter) | 15.4 MB | 20.6 MB | see below |

- **Dependency count method.** `cargo tree -p rustx-app --no-default-features --features X -e normal --prefix none | sort -u | wc -l`.
- **View engine size.** `docs/architecture/rustx-view-prototype.md` reports
  175 crates compiled against 299 for the Blitz engine, and 15.9 MB against
  35.5 MB. That is an older measurement with a different method (crates
  compiled in a cold release build of `apps/counter`). Do not compare it
  with 395/490.
- **When QuickJS starts in `native`.** `Js::start` runs at the first React
  (`fm`) task, or at boot when `index.html` carries its own `<script>`
  (`crates/rustx-native/src/apply.rs:272-284`). A `native` app with no
  React and no page script never creates a QuickJS runtime. At start-up
  `native` only installs a script handler and the app title
  (`crate::js::install()`, `js::set_app`).
- **`apps/counter` is not a `native-core` app.** Its default feature is
  `native = ["rustx/native-core", "rustx/js"]`, and its `index.html` holds a
  CI script, so QuickJS starts at boot. The benchmark project
  `bench/counter-rustx` is pure `native-core`. Measuring `apps/counter`
  measures the JS engine too.
- **`rustx-native`'s own default** is `["js", "webgl", "audio"]`. A crate
  that depends on `rustx-native` directly gets QuickJS, EGL and cpal.
  `cargo test -p rustx-native` tests that configuration, not `native-core`.
- **Workspace feature unification.** `cargo build --workspace` enables
  `js`, `webgl` and `audio` for every app, including apps that declare
  only `native-core`. Build and measure per package (`-p`).
- **tokio.** The facade always pulls `tokio` with `features = ["full"]`.
  The runtime itself starts at the first future
  (`crates/rustx-runtime/src/runtime.rs:50`).

---

## 2. Strengths

- **Compiler invariants.** Generated files keep the `.rsx` line count
  (`transpile.rs:132-162`). Errors are always in `.rsx` coordinates
  (`error.rs`). A position map covers copied runs and regions (`map.rs`).
- **LSP robustness.** Framing survives bad frames (`rpc.rs`).
  `catch_unwind` wraps every compiler call (`rustx-lsp/src/lib.rs:43`).
  `didChange` bursts are coalesced (`lib.rs:219-272`). A dead
  rust-analyzer restarts with its shadows re-sent (`lib.rs:183-205`).
- **Build hygiene.** Write-if-changed (`build.rs:216-246`) prevents rebuild
  loops. `rustx dev` keeps the last good window on a failed build.
- **Ownership model.** `!Send` state on one UI thread. Workers write
  through `Poster`/`Remote` mailboxes. Tasks are cancelled when their
  component drops. Cleanup is Rust `Drop` end to end, and `shut_down`
  unmounts roots before the async runtime stops.
- **Panic containment** at every developer-code boundary: handlers, jobs,
  frame callbacks, remote writes (`frame.rs:203,219`, `state.rs:1020`,
  `mount.rs:276`, `panics.rs:16`).
- **Painting.** Damage-tracked CPU raster with buffer age, scroll by copy,
  paced redraws, input frames that skip pacing, throttled invisible
  animations (`STILL_GAP`).
- **Lean feature split.** QuickJS is absent from `native-core` and starts
  lazily in `native`.
- **Vendor patches** are documented and tested: layout skips undamaged
  subtrees, colour-only changes repaint without relayout, glyph atlas pages
  of 4 MiB instead of 64 MiB.
- **rustx-os structure.** One file per capability per OS. Other-OS modules
  are type-checked in tests (`rustx-os/src/lib.rs:126-149`). Unsupported
  cases refuse with a sentence.
- **Tests.** 676 tests passed in the compiler, LSP, CLI and macro crates
  during the audit (381 + 142 + 134 + 19), 81 in the VS Code extension,
  and 1510 in the last Windows gates run.
  Test names read as specifications.

## 3. Weaknesses

- The compiler analyses Rust as text (`promote.rs` 2.8k lines, `rewrite.rs`
  1.7k). It is fragile and has superlinear hotspots (C1).
- The editor shows only rustx's own errors. Rust type and borrow errors
  appear only after `cargo build` (L3).
- The LSP is single-threaded and synchronous, with hand-written JSON (L1, L2, L9).
- Every state change re-renders and diffs the whole root (R3). State
  bookkeeping is quadratic (R2). Keyed cleanup had a correctness bug (R1, fixed in `136cc4d`).
- `.rsx` events have no `stopPropagation`, `preventDefault` or capture (R7).
- Idle windows wake 10 times a second (native) or about 60 times a second
  (view) (R4, V8).
- The in-process engine still speaks the webview's JSON protocol (R9).
- rustx-view lacks animations, pseudo-elements, web fonts, transparency,
  file drop and virtualisation. Style and layout are O(N) per change.
- macOS is largely unverified: 18 of 26 `rustx-os/src/macos/*.rs` files say
  they were never compiled for or run on a Mac.
- Linux services depend on external programs (`xclip`, `wl-copy`,
  `zenity`, `notify-send`, `curl`).

## 4. Technical debt

- Four copies of line/column math (C7). Seven `find_word` callers with an
  unbounded search (C1).
- Hand-written JSON and LSP types (L9). Hand-written TOML editing (L7).
- Dev-watch roots duplicated between the macro and `rustx dev` (D1).
- The `pieces` thread-local in `emit.rs:411-566` couples parse and emit.
- Webview-era protocol and comments still drive the native engine. The
  `rustx-native` crate doc says React/canvas/GPU are "not here yet"; the
  code has them.
- Per-window state in globals and thread-locals (`WHOLE`, `STILL_FRAMES`,
  `WANTED`, `OPS`, `ON_TICK`) blocks real multi-window.
- `damage.rs` (1547 lines) and `window.rs` are copied between the two
  engines (V10).
- Three `.desktop` writers (O7). An orphan `tasks` module (O1).
- `eprintln!` diagnostics instead of a logging facility.
- Stale doc headers: CEF handles, "never run" on files that now run on
  Linux, a prototype doc listing implemented features as missing (O4).

## 5. Risks

- **Silent state corruption in lists** (R1): removed rows kept their state
  and came back. Fixed in `136cc4d`; listed because it shipped in 0.7.2.
- **Frame budget blown on large pages** (R2, R3): 43.6 ms at 1 000 keyed
  rows, before Blitz does any work.
- **Persistent start-up crash** from a corrupt QuickJS bytecode cache (R5).
  Fixed in `e193535`; listed because it shipped in 0.7.2.
- **Builds from unsaved editor text** (L5), rare and not reproducible.
- **Claims ahead of evidence**: README dependency claims (A2), a
  compatibility table measured on an engine that no longer exists, a
  three.js test that passes without WebGL (A3), a jump list that is never
  compiled (O1), macOS code never run.
- **CI blind spots**: no Linux or macOS `cargo test --workspace`, no
  rustx-view `gpu` build, no performance job, GPU paths never render.
- **Benchmark claims** rest on one machine, one run per cell, a manual
  protocol and no raw data (see `docs/benchmark-methodology.md`).

---

## 6. Findings

Format for each finding: where, current behaviour, problem, impact,
solution, regression risk, validation. IDs: C compiler, L LSP, D CLI, R
DOM/runtime/native engine, V view, O OS/platform, A apps and docs, B
benchmarks.

### 6.1 Compiler

#### C1 — Transpile time grows superlinearly with page size [P0]
- **Where:** `crates/rustx-compiler/src/promote.rs:1343-1356` (`occurrences`), `promote.rs:2564-2578` (`find_word`), `promote.rs:330` and `:533` (`shared_of(source)` inside per-component and per-helper loops), `parse.rs:314` (`component_signatures(self.source)` per nested region).
- **Now:** `find_word` searches `source[index..]`, the rest of the file, not the span. This repeats per span × page-level name × component. `shared_of` reruns over the whole file for every component. `component_signatures` rescans the file for every nested JSX region.
- **Problem:** roughly O(components × names × spans × file length). Measured (release, best of 20, loaded machine): 287 lines 13 ms; 1 329 lines 0.57–0.60 s; 1 741 lines (remote-files) 2.9–3.6 s. On remote-files, `promote_state` takes 1.9–2.4 s; scan 1–3 ms, parse 42–100 ms, emit 44–54 ms. gdb sampling: 10 of 12 samples in `find_word ← occurrences ← names_used`.
- **Impact:** seconds per build of large apps in the proc macro; `tests/pages.rs` takes 110–136 s; the LSP stalls (L1).
- **Solution:** a bounded `find_word_in(source, word, from, until)` that checks word boundaries against the full source; hoist `shared_of` above the loops; compute `component_signatures` once and pass it through `Cursor`; later a `LineIndex` and one tokenisation per file.
- **Risk:** low; pure functions. Hoisting `shared_of` alone was tried in a scratch copy: byte-identical output on three large pages, about 0.4 s saved of 1.7 s.
- **Validation:** transpile every `apps/**/*.rsx` before and after; output must be byte-identical. Add a perf guard: a synthetic 2 000-line page under 100 ms in release.
- **Status:** **partly done, `d2a646f`.** Bounded search in `occurrences` and `shared_of` read once. Its commit message reports remote-files from 1.77 s to 0.21 s per transpile and byte-identical output on all 89 pages in `apps/`. Still open: `component_signatures` once per transpile, the perf guard test, the `LineIndex`.

#### C2 — A `}` inside a comment in `{…}` closed the attribute [P0] — **done, `aff1eb0`**
- **Where:** `crates/rustx-compiler/src/scan.rs` (`skip_braces`, `skip_comment`).
- **Was:** `skip_braces` skipped strings, chars and raw strings but not comments, and block comments did not nest. `<button onClick={move |_| { // a } … }}>` gave `unclosed tag <button>`. This is the glass-notes report in `BUG.md`.
- **Fix:** `skip_braces` skips comments; block comments nest as in Rust. Tests in `tests/scan.rs` and `tests/emit.rs` cover blocks, nested closures, `match`, several handlers, strings, raw strings and comments, and parse the emitted Rust with `syn`.
- **Remaining validation:** `cargo test -p rustx-compiler` on the committed tree (the audit ran it with the patch still uncommitted: 381 passed).

#### C3 — One error per compile [P2]
- **Where:** `transpile.rs:96-129` (`?` at every stage), `rustx-lsp/src/diagnostics.rs:27-56`.
- **Now:** the first refusal stops the compile; the editor shows at most one underline per page.
- **Impact:** one fix–save–see loop per mistake.
- **Solution:** recover in `parse` (skip to the next sibling tag or closing `}`), collect `Vec<CompileError>`, keep the first for `Display`.
- **Risk:** medium; cascading false errors. Limit to one error per region.
- **Validation:** a page with two independent mistakes gives two diagnostics.

#### C4 — The macro restages and recompiles every page on every build [P2]
- **Where:** `crates/rustx-macros/src/lib.rs:88-110`, `:396-466` (`stage` copies `app/` into `target/rustx-tree-<pid>`, then `compile_app`).
- **Now:** any edit reruns the whole expansion; only unchanged writes are skipped.
- **Impact:** build cost scales with app size, not change size.
- **Solution:** a per-page content-hash cache (key includes the compiler version); stage only `system/` pages.
- **Risk:** low to medium.
- **Validation:** time `cargo build` after touching one page of remote-files, before and after.

#### C5 — The compiler and macro run unoptimised in this monorepo [P2]
- **Where:** root `Cargo.toml:37-38` (only `[profile.dev] debug`).
- **Now:** dev builds of `apps/*` and the `pages` test run the transpiler at opt-level 0. `rustx new` projects already set `[profile.dev.package."*"] opt-level = 2` (`rustx-cli/src/new.rs:206-208`).
- **Impact:** `tests/pages.rs` 110–136 s; slower monorepo app builds.
- **Solution:** `[profile.dev.package.rustx-compiler] opt-level = 3`, same for `rustx-macro`, or `[profile.dev.build-override] opt-level = 3`.
- **Risk:** none at run time; a longer first build.
- **Validation:** time the `pages` test before and after.

#### C6 — Repeated expansion in `pieces::expanded` [P3]
- **Where:** `crates/rustx-compiler/src/emit.rs:499-566`.
- **Now:** each stand-in is expanded up to three times; work multiplies with nesting depth. Not a measured hotspot (emit 13–54 ms on the largest pages).
- **Solution:** expand once bottom-up and memoise.
- **Risk:** low. **Validation:** a synthetic page with 10 levels of nesting, timed.

#### C7 — Line/column math in four places, O(N) per call; CRLF offset drift [P3]
- **Where:** `error.rs:24-37`, `emit.rs:40-48`, `rewrite.rs:1400-1405`, `transpile.rs:48-57`.
- **Now:** each call scans from the file start. `as_written` counts `text.len() + 1` per `lines()` entry, so the byte offset drifts by one per line on CRLF files. Latent: no caller reads that offset today.
- **Solution:** one `LineIndex` built once per transpile.
- **Risk:** low. **Validation:** a CRLF unit test on `as_written`.

#### A1 — rustx-view CSS warnings print for every engine [P2]
- **Where:** `crates/rustx-macros/src/lib.rs:538` (`check_styles`, called at `:294`), `crates/rustx-compiler/src/css.rs:538` (`report`).
- **Now:** every build prints `warning: …; rustx-view draws the rest of the sheet` without checking whether the app uses `view`. A local workspace check printed 277 such lines for rules Stylo supports.
- **Problem:** noise; the CI gates regex (`scripts/gates.ps1:148`) counts them as clippy diagnostics. The last red run reported "116 diagnostic(s)" for 1 real error.
- **Solution:** report only when the `view` feature is on, or behind an opt-in.
- **Risk:** low. **Validation:** a `native-core` app build prints no CSS-subset warning; a `view` build still does.

#### Open compiler items from `BUG.md` (not re-verified by the audit)

| Item | Status in `BUG.md` | Known workaround |
|---|---|---|
| `let x = store.mutating_method();` fails with E0596 | open on purpose: a mutable copy would lose the mutation; the compiler cannot see `&self` vs `&mut self` | write the result into a field, then read it |
| Two `pub` items with the same name in two root modules do not compile (mnemo) | open | rename |
| A page `let mut` is shared by name across all pages (mnemo) | open | prefix names per page |
| `.get(` is read as a write once any type has `get(&mut self)` (mnemo) | **fixed for std collections, `2a29cda`**: their read methods count as `&self`, so `HashMap::get` in a render is accepted. An app type's own `get(&mut self)` was not re-checked | rename the method |
| `Ok(p) if cond \|\| flag =>` in a `match` is read as a write of `flag` (mnemo) | **fixed, `2a29cda`**: the `=>` of a match arm is no longer read as an assignment | — |

### 6.2 LSP and CLI

#### L1 — The LSP transpiles every change twice, on the read loop [P0]
- **Where:** `crates/rustx-lsp/src/lib.rs:540-543` (`published`), `diagnostics.rs:28`, `shadow.rs:47`.
- **Now:** `diagnostics::of(text)` and `shadow::of(uri, text)` each call `transpile` on the same text, on the thread that reads stdin.
- **Problem:** double work; no message (hover, completion, next `didChange`) is read meanwhile.
- **Impact:** measured, one `didOpen` of remote-files with the debug server and no rust-analyzer: 17.4 s, with one transpile. Inside an app, a change pays two.
- **Solution:** transpile once and derive both; move compilation to a worker with "latest version wins"; C1 brings the cost to milliseconds.
- **Risk:** low for the single transpile; medium for threading (ordering of shadow, version and downstream calls).
- **Validation:** a protocol test timing `didOpen` on remote-files; a test that counts one compile per change.

#### L2 — The rust-analyzer bridge blocks the server for up to 15 s [P1]
- **Where:** `crates/rustx-lsp/src/downstream.rs:29,43,183-254`, `lib.rs:768-773`, `lib.rs:803-836`, `lib.rs:508`.
- **Now:** each forwarded request waits 3 s (`PATIENCE`), then retries a `null` answer for 12 s (`AGAIN`). The "picked file" path sends two full-file `didChange`s per question. One question in flight. `$/cancelRequest` is ignored.
- **Impact:** while rust-analyzer warms up, or on any `null` hover, diagnostics stop updating for up to 15 s; stale requests pile up.
- **Solution:** a dispatcher with a pending map; asynchronous forwarding; forward `$/cancelRequest`; progress-aware retry using `$/progress` (needs L4).
- **Risk:** medium; a rewrite of the request path. `tests/downstream.rs` and `tests/protocol.rs` cover id matching.
- **Validation:** a fake downstream that delays 10 s; a `didChange` sent meanwhile must publish within 100 ms. A cancel test.

#### L3 — rust-analyzer diagnostics are dropped [P1]
- **Where:** `downstream.rs:246` (every message with a `method` is skipped), `lib.rs:540-541`.
- **Now:** `publishDiagnostics` for the shadow `.rs` is discarded. Between questions these notifications pile up in an unbounded `mpsc` channel.
- **Impact:** type and borrow errors are invisible until `cargo build`; memory grows per keystroke when no question is asked.
- **Solution:** a reader thread that routes answers to the pending map, maps shadow diagnostics back with `PositionMap::to_rsx_position`, merges them with compiler diagnostics, and drops the rest.
- **Risk:** medium; imprecise columns on rebuilt lines; filter diagnostics in generated glue.
- **Validation:** a protocol test with a canned `publishDiagnostics`; manual check with `let x: u32 = "a";`.

#### L4 — rust-analyzer gets empty client capabilities [P1]
- **Where:** `downstream.rs:369-376` (`"capabilities":{}`).
- **Now:** snippets, markdown hovers and completion resolve are off; auto-import completions are therefore off. The server's own resolve path (`lib.rs:474-494`, `867-907`) is dead in practice.
- **Solution:** forward the editor's capabilities, filtered to what the proxy can translate; set `general.positionEncodings: ["utf-16"]`.
- **Risk:** medium; rust-analyzer may then send client requests that must be answered.
- **Validation:** `RUSTX_LSP_TRACE=1` handshake; a protocol test; completing an unimported type inserts a `use`.

#### L5 — The LSP writes unsaved text into the build's include directory [P1]
- **Where:** `crates/rustx-lsp/src/shadow.rs:41-70`, `rustx-compiler/src/build.rs:285-287`, `rustx-lsp/src/crate_for_pages.rs:27-48`.
- **Now:** each compiled burst writes `target/rustx-pages/<page>.rs` (unsaved buffer plus `use super::*;`) — the same file `#[rustx::main]` `include!`s.
- **Problem:** cargo fingerprints go stale, so the next build recompiles. A write between the macro's write and rustc's read builds the binary from unsaved text (read, not reproduced).
- **Solution:** a separate `target/rustx-editor/` root with copies of `pages.rs` and the pages.
- **Risk:** low to medium; keep the pages under the crate root for rust-analyzer.
- **Validation:** edit with the LSP running, then `cargo build -v` reports the app `Fresh`; a test that `shadow::of` never writes under `generated_directory`.

#### L6 — A second full dependency build per app for rust-analyzer [P1]
- **Where:** `crate_for_pages.rs:54-72` (standalone `[workspace]`), `downstream.rs:364-367`.
- **Now:** measured `target/rustx-pages/target`: 908 MB (agenda), 906 MB (remote-files), 177 MB (glass-notes).
- **Impact:** minutes before the first completion in a fresh app; about 1 GB of disk per app opened. The disk filled during the audit.
- **Solution:** pass a shared `cargo.targetDir` (or `CARGO_TARGET_DIR`) to rust-analyzer.
- **Risk:** low; two apps share a lock.
- **Validation:** open two apps; `du -sh` shows one new target dir.

#### L7 — The editor-crate manifest loses dependencies [P1]
- **Where:** `crate_for_pages.rs:80-125` (`dependencies_of`, `absolute_paths_in`).
- **Now:** only lines under `[dependencies]` are copied. Target-specific tables, `[dependencies.foo]` tables and `workspace = true` are lost. Evidence: `apps/remote-files/Cargo.toml:18` declares `libc`; the generated manifest lacks it.
- **Impact:** types become `{unknown}` in pages of most real apps.
- **Solution:** generate from `cargo metadata`, depend on the app crate itself, or edit with `toml_edit`.
- **Risk:** low. **Validation:** unit tests on target-specific, table-form and inherited deps; hover on `libc::` in remote-files.

#### L8 — The downstream writer copies the file several times per keystroke [P3]
- **Where:** `downstream.rs:317-331`.
- **Now:** the trace string is formatted even with tracing off; a second copy goes to `sent`; past 256 KB, `drain` shifts 256 KB per write.
- **Solution:** read the trace flag once (`OnceLock<bool>`); a ring buffer or no buffer outside tracing and tests.
- **Risk:** none. **Validation:** `tests/downstream.rs`.

#### L9 — Hand-written JSON in the LSP [P3, debt]
- **Where:** `crates/rustx-lsp/src/json.rs`, `wire.rs`, `lib.rs:914-957` (`cut_result` finds the first `"result"` substring), `lib.rs:602`.
- **Problem:** each new feature adds string surgery.
- **Solution:** `serde_json` + `lsp-types` when L2 and L3 are restructured.
- **Risk:** medium (wide change). **Validation:** existing protocol tests.

#### D1 — `rustx dev` does not watch everything the build reads [P1]
- **Where:** `crates/rustx-cli/src/dev.rs:58-66` (roots `app`, `src`, `system`) vs `crates/rustx-macros/src/lib.rs:723-728` (`bundle_inputs` reads `components/` and `lib/`).
- **Now:** editing `components/ui/*.tsx`, `lib/` or `Cargo.toml` triggers no rebuild; `.mjs` is not a watched extension.
- **Impact:** stale UI in dev with no message.
- **Solution:** one shared list of roots and extensions exported by `rustx-compiler`.
- **Risk:** low. **Validation:** a unit test that dev roots ⊇ macro inputs.

Minor (no action needed now): literal `\r` in two string literals (`downstream.rs:370`, `lib.rs:146`); `Downstream::exists()` spawns `rust-analyzer --version` during `initialize` (50–300 ms through rustup); the dev watcher polls every 100 ms. CLI start-up showed no issue.

### 6.3 DOM and runtime

#### R1 — Removing keyed row `1` while row `10` exists leaks row `1` [P0]
- **Where:** `crates/rustx-dom/src/state.rs:735-750` (`end_render`, `gone`).
- **Now:** a row counts as present if any reached path `starts_with` its key text; `"10".starts_with("1")`.
- **Reproduced** (probe): keys `["1","10"]`, re-render with `["10"]`: `end_render()` returns `Err("the value kept at p:1:1 was not reached…")` and row `1`'s value is not dropped until exit.
- **Impact:** leaked state; `Drop` never runs (files, devices, tasks stay open); a re-added row resurrects stale state; a false warning on every such render.
- **Solution:** compare the first segment exactly (a `HashSet<&str>` of reached first segments), as `drop_key` already does (`state.rs:813-815`).
- **Risk:** low. **Validation:** a test with rows `1`, `10`; remove `1`; assert its `Drop` ran and `end_render()` is `Ok`.
- **Status:** **done, `136cc4d`.** First path segment compared exactly; test added in `crates/rustx-dom/tests/keep.rs`.

#### R2 — `end_render` and child bookkeeping are O(n²) [P0]
- **Where:** `state.rs:740-750`, `:765-770`, `:784-789` (Vec membership over `(Slot, String)`), `:178-183` (`component_at`), `:719-724`, `:430-435` (two full `CHILD_IDS.retain` per dropped instance).
- **Measured** (probe, release, one cell per keyed row, second render): 1 000 rows 43.6 ms; 4 000 rows 393 ms; 8 000 rows 1.31 s. Rows as child components: re-render 5.9 / 26.8 / 91 ms; removing all rows 8.2 / 97 / 439 ms.
- **Impact:** a 1 000-row list with per-row state misses a 16 ms frame on every keystroke anywhere on the page (whole-root re-render, R3).
- **Solution:** `HashSet` beside the ordered `Vec`s; an `IndexSet` for children; reverse maps so `drop_instance` is O(1).
- **Risk:** medium-low; keep child order.
- **Validation:** existing rustx-dom tests; an ignored timing test at 10 000 rows; probe re-run expecting linear scaling.

#### R3 — Every state change re-renders and diffs the whole root [P1, structural]
- **Where:** `crates/rustx-runtime/src/render.rs:262-266` (`take_dirty().map(root_of)`), `:311-350` (`re_render`), `crates/rustx-dom/src/state.rs:234`.
- **Now:** a leaf click reruns every component under the root, allocates a new tree, diffs it all and emits `ReplaceHandlers` for every tag with handlers.
- **Impact:** CPU per interaction scales with page size. A documented design choice, and the main limit for large UIs.
- **Solution:** re-render only the dirty component's subtree (record per-instance path ranges in `Mounted`); compiler-generated memo when props are `PartialEq`-equal; skip `ReplaceHandlers` for the same closure identity.
- **Risk:** high (identity, effect order, keyed state). Behind a feature flag.
- **Validation:** count `renders()` and patches for a leaf click on the 9 000-node fixture; frame time with `RUSTX_FRAME_LOG=1`.

#### R4 — Async results wait up to 100 ms; idle windows wake 10 times a second [P1]
- **Where:** `crates/rustx-dom/src/state.rs:1145-1160` (`Remote::post` does not wake), `crates/rustx-native/src/host.rs:588-593` (thread: `sleep(FLOOR.max(16 ms)); host::wake()`), `crates/rustx-runtime/src/host.rs:31` (`FLOOR = 100 ms`). `Poster::post` does wake (`frame.rs:98-101`).
- **Now:** a `task` result written from a tokio worker is applied at the next floor tick. The floor thread runs for the life of the window.
- **Impact:** +0–100 ms on every async result (read). The UI thread runs a frame 10 times a second while idle (read). Not measured with `perf` or `powertop`.
- **Correction to one source report:** the view/OS report says the native engine wakes every 16 ms. The code sleeps `FLOOR.max(16 ms)` = 100 ms. The 16 ms floor is in rustx-view (V8).
- **Solution:** a waker on `Mailbox`, called when it goes from empty to non-empty; then remove the floor, or keep about 1 s as a safety net during transition.
- **Risk:** low-medium; find other writers that relied on the floor (`pictures::present`, stores written from threads).
- **Validation:** a test that `Remote::set` from another thread wakes the engine within 1 ms; `perf stat -e sched:sched_wakeup` on an idle window before and after.
- **Status:** **partly done, `8bb86f0`.** `Remote::post` now calls a waker the runtime installs (`host::wake`); test `a_remote_write_wakes_the_engine_instead_of_waiting_for_its_floor_tick` in `crates/rustx-dom/tests/remote_wake.rs`. The 100 ms floor thread stays until every unannounced writer is audited, so idle wakeups are unchanged.

#### R8 — Re-entrancy panics in `cell`, `keep_at` and `State::update` [P2]
- **Where:** `state.rs:376-391` (`cell`), `:577-583` (`keep_at`), `:293-296`, `:306-310`, `:299-302`.
- **Reproduced:** `keep_at(S, || cell(S2, || 1))` panics `RefCell already borrowed` (`state.rs:381`); `st.update(|v| *v += st2.get())` on a clone of the same state panics.
- **Impact:** a builder that declares state, or an `update` that reads the same state, panics inside render; the frame catches it and the page silently does not update.
- **Solution:** look up, release the borrow, build, insert (as `effect_at` does); a clear message for `update`.
- **Risk:** low. **Validation:** both probe cases as tests in `crates/rustx-dom/tests/state.rs`.

#### R13 — Smaller runtime items [P3]
- `mark_dirty` uses `Vec::contains` (`state.rs:325-330`): O(n²) when one write marks many readers.
- `mount_when_ready` leaves a no-op frame callback registered forever (`crates/rustx/src/lib.rs:1378-1389`).
- The tokio runtime uses one worker per core (`runtime.rs:91-98`); a cap of 2 fits a small-memory budget.
- The `Remote` mailbox is unbounded between frames (`state.rs:1145-1157`).
- `compare_keyed` reindexes after each Move/Insert (`diff.rs:353,363,405`) and has no LIS: up to n−1 moves for a reversal.

#### Done on this branch
- **List item placed after a static sibling** (`BUG.md`, mnemo) — **done, `b55d314`**. `place()` in `crates/rustx-runtime/src/render.rs` looked for the next node only inside the list's fragment; a new last item was appended after a static sibling written below the list. It now climbs out of fragments (`following`).

### 6.4 Native engine and JavaScript

#### R5 — QuickJS bytecode cache: non-atomic writes, unvalidated reads [P1]
- **Where:** `crates/rustx-native/src/js.rs:431-447` (`cache_file`), `:505-509` (`std::fs::write`), `:515-523` (`JS_ReadObject` on `~/.cache/rustx/js/<fnv>-<len>.qjsbc`).
- **Now:** bundles ≥ 64 KB are compiled once and the bytecode is executed on later runs. Key: FNV-1a(source + rustx-native version) and length.
- **Problem:** a truncated file (crash, two instances writing) or bytecode from another QuickJS-NG build with the same rustx version reaches `JS_ReadObject`, which only checks a version byte.
- **Impact:** rare, but a crash at every start until the cache is deleted (read, not reproduced).
- **Solution:** temp file + rename; a header with magic, QuickJS/rquickjs version, length and a strong hash, checked before reading; on failure delete and recompile.
- **Risk:** low. **Validation:** a test that a truncated or flipped cache file is rejected and recompiled.
- **Status:** **done, `e193535`.** Files carry a mark, a length and an FNV-1a checksum; they are written to a temporary file and renamed, and deleted and recompiled when the check fails. Note: FNV-1a detects truncation and accidental damage, not deliberate tampering; the "strong hash" of the proposal was not used. Tests in `js.rs`: `a_whole_cache_file_gives_its_bytecode_back`, `a_truncated_damaged_or_old_cache_file_is_refused`.

#### R6 — One OS thread per JS timer deadline [P2]
- **Where:** `js.rs:135-150` (`wake_in` spawns a sleeping thread), called each JS tick (`js.rs:375-377`).
- **Now:** with `requestAnimationFrame` or `setInterval(16)`, a new thread starts about every frame (read).
- **Solution:** one timer thread with a `Condvar`, or store the deadline and use winit `ControlFlow::WaitUntil`.
- **Risk:** low. **Validation:** count `clone` calls (`perf trace -e clone`) on an rAF page; `tests/js.rs`.

#### R7 — `.rsx` events: no capture, `stopPropagation` or `preventDefault` [P2]
- **Where:** `crates/rustx-native/src/events.rs:49-76`, `crates/rustx-dom/src/element.rs:345-385`, `crates/rustx-runtime/src/mount.rs:254-279`.
- **Now:** every ancestor with a handler receives the event; default actions cannot be cancelled from Rust.
- **Impact:** a delete button in a clickable row fires both; a backdrop click closes a dialog when the body is clicked; Enter in a textarea cannot be intercepted.
- **Solution:** run handlers in chain order from `Collect::handle_event` and call `stop_propagation`/`prevent_default`, or return flags through `dispatch`; add capture names.
- **Risk:** medium (handler order vs Blitz default actions).
- **Validation:** tests for nested listeners, stop, and prevent on Enter in a textarea.

#### R9 — The in-process engine uses the webview's JSON protocol [P2, structural]
- **Where:** `crates/rustx-runtime/src/dom.rs:158-170,103-105`, `crates/rustx-native/src/apply.rs:445-450`, `events.rs:89-170`, `js.rs:315-352`, `crates/rustx-native/js/dom.js:84`, `js.rs:650`.
- **Now:** each DOM op is a `serde_json::Value` array with a string verb, parsed back by the engine. Each event builds 2–3 maps per listener. JS ↔ Rust passes JSON strings.
- **Impact:** allocation per op and per event; untyped op stream. Not measured.
- **Solution:** a typed `enum Op` applied directly by the native engine; JSON only for headless/view; typed event struct.
- **Risk:** medium (protocol shared with headless and view). Keep a round-trip test.
- **Validation:** a 10 000-row mount microbench (ops/s, allocations with `mem-trace`); `ops_never_panic` adapted.

#### R10 — `localStorage` rewrites the whole file on every `setItem` [P2]
- **Where:** `crates/rustx-native/js/dom.js:492-495`, `js.rs:1342-1346`, `crates/rustx-os/src/data.rs:138-152`.
- **Impact:** serialise + create + rename per keystroke on the UI thread for libraries that persist on every change.
- **Solution:** mark dirty; flush at most every N ms, on idle, and on close (also before `process::exit(0)` at `host.rs:286,651`).
- **Risk:** low. **Validation:** 1 000 writes give one file write per window; close-and-reopen persistence test.

#### R11 — Panics outside handler boundaries take the app down [P2]
- **Where:** `crates/rustx-native/src/host.rs:279-297` (`run_frame`), `:342-450` (`window_event`); only GPU start is guarded (`render.rs:383`).
- **Now:** a panic in Blitz mutation/style/layout/paint, in a QuickJS host function or in `doc.apply` unwinds through winit.
- **Impact:** exit without `shut_down`: no component `Drop`, pending `localStorage` lost, window state not saved.
- **Solution:** `catch_unwind` around `run_frame` and paint; report once; after N consecutive failures run `shut_down` and exit.
- **Risk:** low. **Validation:** a headless test with a panicking host function.

#### R12 — JS `prefers-color-scheme` is read once, with blocking `gsettings` [P2]
- **Where:** `js.rs:57-88` (`OnceLock`, up to two `gsettings` spawns), `:1357-1359`; Blitz follows `ThemeChanged` (`vendor/blitz-shell/src/window.rs:729-733`).
- **Impact:** after an OS theme switch, CSS follows but `matchMedia` in React does not; the first call blocks the UI thread for one or two process spawns.
- **Solution:** read the Blitz viewport colour scheme; notify `matchMedia` listeners.
- **Risk:** low. **Validation:** a headless test toggling the scheme.

#### R14 — Flaky real-time audio test [P3]
- **Where:** `crates/rustx-native/tests/audio.rs:24-40` (10 s deadline).
- **Measured:** alone, 9.40 s. In the full `cargo test -p rustx-native` run on the loaded machine it failed twice.
- **Solution:** a 30 s deadline, or skip without a device or under CI.
- **Risk:** none. **Validation:** run it 10 times under `stress -c $(nproc)`.

#### Smaller native items [P3]
- `Js::call` reads `RUSTX_JS_PROFILE` on every call and formats `"event {kind}"` per event (`js.rs:265`, `:345`).
- `Collect::handle_event` allocates a `String` per chain node (`events.rs:52`).
- `WHOLE` and `STILL_FRAMES` are process-global (`render.rs:282-286`).
- `Gpu::start` swaps the process-wide panic hook (`render.rs:379-395`); panics on other threads in that window print nothing.
- A programmatic close calls `process::exit(0)` without saving the window placement (`host.rs:283-287`).
- `rustx-native` built as `native-core` emits 9 dead-code warnings: JS-only helpers in `apply.rs`, `events.rs`, `text.rs` are not `#[cfg(feature = "js")]`.
- `mallopt(M_ARENA_MAX=1)` and `malloc_trim` (`host.rs:514,524`) may slow multi-threaded allocation (Stylo, tokio, vello). Not measured.
- The `DOC` raw pointer used by JS host functions (`js.rs:90-95`) is sound only if no host function re-enters `with_doc`. Not enforced; add a re-entrancy flag.

#### Done on this branch
- **Tint and rounded corners from `Config`** — **done, `60f937b`**. `Config::tint(r, g, b, alpha)` and `Config::corner_radius(px)` are painted by the native engine (`damage.rs`, `host.rs`). A transparent window forces `html` and `body` transparent in the user-agent sheet (`ua.rs`). Native engine only; rustx-view ignores both (see V1).

### 6.5 View engine (`rustx-view`)

#### V1 — rustx-view ignores the window plan [P1]
- **Where:** `crates/rustx-view/src/lib.rs:1759-1765`; `rustx_runtime::window::planned()` is never called in the crate.
- **Now:** only title, size and decorations apply. Min/max size, resizable, centered, position, always-on-top, remember, transparent, blur, zoom, background, icon, and now tint and corner radius, do nothing.
- **Impact:** switching engines changes behaviour with no error.
- **Solution:** factor `Placement`/`place`/`remembered`/`icon` (`rustx-native/src/host.rs:106-243`, `window.rs:94-115`) into a winit-only helper both engines use.
- **Risk:** low. **Validation:** a headless attribute test; `apps/counter --features view` with `min_size`.

#### V2 — Rich-editor state leaks into reused node slots [P2]
- **Where:** `lib.rs:318-342` (freed-node cleanup omits `view.rich` and `last_rich`), `view.rs:859-868`.
- **Impact:** a new `<rx-editor>` in a reused slot with the same value (often `""`) inherits the old undo history; removed editors are never freed.
- **Solution:** remove the entry and reset `last_rich` in the freed loop.
- **Risk:** very low. **Validation:** mount, type, unmount, remount at the same slot; `undo()` is a no-op.

#### V3 — Image cache: unbounded, never invalidated, decoded on the UI thread [P2]
- **Where:** `view.rs:485-498`.
- **Impact:** RSS grows in galleries; a missing image never appears later; a rewritten image never refreshes; a large JPEG stalls a frame.
- **Solution:** LRU by decoded bytes; drop unreferenced entries; retry failures; decode on a worker.
- **Risk:** low. **Validation:** 200 distinct images stay under the cap.

#### V4 — Whole-tree restyle on hover/focus; new `TaffyTree` on every layout [P2]
- **Where:** `view.rs:504-527`, `:534-597`, `:604`.
- **Measured** (release, one run, loaded machine): 10 000 rows: layout 4 149.6 ms, scroll notch median 9.796 ms, worst 70.899 ms, VmHWM 205 716 kB. 10 000 paragraphs: open 4 037.9 ms, a key 8.44 ms, VmHWM 206 348 kB.
- **Impact:** any relayout on a large page pays the full cost again.
- **Solution:** restyle only the changed hover/active/focus chains; keep the `TaffyTree` and `mark_dirty`.
- **Risk:** medium (selector invalidation). **Validation:** `a_hover_that_changes_only_colors_is_not_laid_out_again` (`view.rs:2907`) plus a 10 000-node hover bench.

#### V5 — Editor undo keeps 500 full copies of the document [P2]
- **Where:** `crates/rustx-ui/src/editor.rs:409-418`; HTML rebuilt per key (`crates/rustx-view/src/rich.rs:673-676`).
- **Impact:** a 1 MB document can hold about 500 MB of undo (computed, not measured).
- **Solution:** inverse operations or touched-range snapshots; a byte cap.
- **Risk:** medium. **Validation:** undo memory under k × document size for 1 000 edits.

#### V6 — GPU path resizes on pixel count; keeps an unused full-size buffer [P3]
- **Where:** `crates/rustx-view/src/lib.rs:487-491`.
- **Impact:** 800×600 → 600×800 never reconfigures the surface; about 33 MB wasted at 4K.
- **Solution:** compare `(width, height)`; drop the marker buffer.
- **Risk:** very low. **Validation:** a size swap under lavapipe with `RUSTX_RENDERER=gpu`.

#### V7 — `quietly` swaps the process-wide panic hook [P3]
- **Where:** `crates/rustx-view/src/gpu.rs:47-60`.
- **Solution:** keep one wrapper hook filtered by a thread-local flag.
- **Risk:** low. **Validation:** a panicking thread during `Gpu::start`.

#### V8 — rustx-view wakes the loop every 16 ms forever [P2]
- **Where:** `crates/rustx-view/src/lib.rs:1946-1951`; each wake runs `frame()` (`lib.rs:1900-1925`).
- **Impact:** about 60 wakeups per second while idle or minimised (read, not measured).
- **Solution:** the runtime announces its next deadline; `ControlFlow::WaitUntil`; a short floor only while a caret, animation or timer is active; none when occluded. Shares the work of R4.
- **Risk:** medium. **Validation:** `perf stat -e context-switches` on an idle window.

#### V9 — Window creation panics instead of returning an error [P3]
- **Where:** `lib.rs:1770` (`expect("a window")`), `:1787-1789` (softbuffer `expect`); `std::process::exit(0)` after `run_app` (`lib.rs:1956`).
- **Impact:** no display server means a panic, not `HostError`; exit skips destructors outside the engine.
- **Solution:** store the error, `event_loop.exit()`, return it.
- **Risk:** low. **Validation:** run without `$DISPLAY`.

#### V10 — `damage.rs` and `window.rs` copied between engines [P3, debt]
- **Where:** `crates/rustx-view/src/damage.rs` (1547 lines, 10-line diff from `rustx-native/src/damage.rs`), `rustx-view/src/window.rs` vs `rustx-native/src/window.rs:1-90`.
- **Problem:** "fixes go to both" is a manual rule. `60f937b` added about 110 lines to the native copy only.
- **Solution:** a shared crate with no Blitz dependency.
- **Risk:** low. **Validation:** both engines' tests.

#### V11 — rustx-view `gpu` feature is never built in CI [P1]
- **Where:** `.github/workflows/ci.yml:143` builds only `a11y`.
- **Now:** `cargo check -p rustx-view --features gpu` could not be verified in the audit (disk full, `ash` build failed with `os error 28`).
- **Solution:** add the check to the `native` job.
- **Risk:** none. **Validation:** CI green with the step.

IME candidate position (`lib.rs:715-727`, no cursor area sent) is a P3 item; see also O5.

### 6.6 OS and platform

#### O1 — The jump-list module is dead code and would not compile on Windows [P1]
- **Where:** `crates/rustx-os/src/tasks.rs`, `crates/rustx-os/src/windows/tasks.rs` (since `be3127a`); no `pub mod tasks;` in `lib.rs:70-108` or `windows/mod.rs:10-34`; `windows/tasks.rs:42` needs `Win32_Storage_EnhancedStorage`, missing from `Cargo.toml:30-81`.
- **Impact:** looks implemented (docs, 4 tests) but is unreachable; tests never run.
- **Solution:** wire it as designed in `docs/performance-roadmap.md` (taskbar/dock menu), or delete it.
- **Risk:** low. **Validation:** `cargo check -p rustx-os --target x86_64-pc-windows-msvc`; `cargo test -p rustx-os tasks`.

#### O2 — Linux clipboard calls block the UI thread with no timeout [P2]
- **Where:** `crates/rustx-os/src/linux/clipboard.rs:106-120` (`Command::output()`), `:131-134` (child not waited on write error); called on the rustx-view event loop (`lib.rs:1006`, `1186`).
- **Impact:** an unresponsive selection owner freezes the app; zombie child on write error.
- **Solution:** spawn, poll `try_wait` for at most 1 s, then kill and wait.
- **Risk:** low. **Validation:** a fake `xclip` that sleeps 10 s; return within 1.5 s.

#### O3 — Linux tray icon disappears when the panel restarts [P2]
- **Where:** `linux/tray.rs:360-368` registers once; no `NameOwnerChanged` handling.
- **Solution:** watch `NameOwnerChanged` for `org.kde.StatusNotifierWatcher` and re-register.
- **Risk:** low. **Validation:** `tests/tray.rs` with a fake watcher that restarts.

#### O4 — Platform docs misstate support [P2]
- **Where:** `rustx-os/src/lib.rs:25-46` (Linux shortcuts and tray "still refuse": false), `linux/window.rs:13-33` and `macos/window.rs:15-28` (CEF handles; CEF is gone), `docs/architecture/rustx-view-prototype.md:26-32` (lists implemented features as missing), `linux/attention.rs:12-16` (stale D-Bus comment), several Linux files saying "jamais lancé".
- **Solution:** rewrite the headers; generate a support table from the `AVAILABLE` constants.
- **Risk:** none. **Validation:** review.

#### O5 — Silent no-op window orders [P3]
- **Where:** `WindowOp::Center`, `SkipTaskbar`, `Print` in `rustx-view/src/window.rs:61,65,69` and `rustx-native/src/window.rs:60,64,68`.
- **Solution:** implement Center with `current_monitor()`, SkipTaskbar per OS; at least refuse once in a sentence.
- **Risk:** low. **Validation:** a test per order.

#### O6 — `WM_NCCALCSIZE` subclass via `SetWindowLongPtrW` [P3]
- **Where:** `windows/window.rs:170-196`; `procedures()` (`:105-117`) never purged; a lock per window message.
- **Solution:** `SetWindowSubclass`/`RemoveWindowSubclass`; purge on `WM_NCDESTROY`.
- **Risk:** low. **Validation:** Windows CI window tests.

#### O7 — Three `.desktop` writers, inconsistent [P3]
- **Where:** `rustx-cli/src/resources.rs:396-425` (`Exec=` unquoted at `:414`), `rustx-cli/src/installer.rs:877-890`, `rustx-os/src/install.rs:393-399` (no `StartupWMClass`).
- **Impact:** a path with a space breaks one entry.
- **Solution:** one `desktop_entry(about, tasks)` in `rustx-os`.
- **Risk:** low. **Validation:** unit test on the text; `desktop-file-validate` when present.

#### O8 — Media Foundation guard counts failed starts [P3]
- **Where:** `windows/media.rs:33-44`.
- **Solution:** count only on success. **Risk:** none.

#### Unsafe review (rustx-os)
349 `unsafe` occurrences (313 blocks) and 224 `SAFETY` comments. `from_raw_parts` uses are bounded by API-returned lengths. macOS `Box::into_raw`/`from_raw` pairs are balanced. No `clippy::undocumented_unsafe_blocks` lint; enabling it would close the 313 vs 224 gap.

### 6.7 Apps

#### A3 — The only three.js app can pass its test without rendering [P2]
- **Where:** `apps/nemo-design/components/nemo/Viewport.tsx:50-57` (text fallback on `WebGLRenderer` failure), `apps/nemo-design/tests/app.rs:29` (skips the export check on "no WebGL" / "no MediaRecorder").
- **Impact:** a green test does not prove three.js drew a frame.
- **Solution:** a scenario that fails when WebGL is absent on a runner that has it, and a pixel check of one frame.
- **Risk:** none. **Validation:** the test fails when the fallback shows.

#### A4 — Headless scripts assert almost nothing [P2]
- **Where:** `apps/*/headless.txt`, run by `scripts/headless.sh` in the CI `native` job.
- **Now:** 13 of 18 apps have a script. 12 of the 13 are `frames 3; monkey 200` (200 random clicks, no assertion). Only `counter` asserts content (9 steps). `agenda`, `camera-demo`, `glass-notes`, `nemo-design`, `remote-files` have none.
- **Impact:** the monkey catches JS errors, refused ops and panics, but not wrong output. The transparent-window app and the three.js app never run in Linux CI.
- **Solution:** add `expect`/`count` steps per app (the audit's ad-hoc zoo and hybrid checks are a start); add scripts for the five missing apps.
- **Risk:** none. **Validation:** CI.

#### A5 — App scenario tests run only on Windows [P2]
- **Where:** `apps/*/tests/` (8 apps) run only in `gates (windows)` via `cargo test --workspace`. Harness comments still describe Chromium and the "3D context" (`apps/zoo/tests/common/mod.rs`).
- **Solution:** run them in the Linux `native` job; update the comments.

#### Other app observations
- `glass-notes` had an unused import (`src/main.rs:10`) and a rustfmt diff; this was the only real cause of the last red `main` run. The app is modified in the working tree; its current state was not re-checked.
- `hybrid` page text still says "Les props traversent comme valeurs V8"; the engine is QuickJS.
- `video-editor` could not be checked on the audit machine (no GStreamer dev packages). Because the workspace unifies `media`, `cargo check --workspace` fails as a whole on such a machine. `cargo check --workspace --exclude video-editor` passed in 9 min 00 s.

### 6.8 Benchmarks

Full critique and the proposed protocol: `docs/benchmark-methodology.md`.

- **B1 [P1]** No benchmark script. The rustx vs GPUI protocol is manual; the XTest click driver is not in the repo; no raw data, repetitions or environment dumps.
- **B2 [P1]** Memory reported as RSS and RssAnon, not PSS/USS; GPU driver memory is not counted; categories differ between CPU- and GPU-painted frameworks.
- **B3 [P2]** CPU time at 10 ms tick resolution; no wall-clock start time; X server/compositor CPU not attributed.
- **B4 [P2]** Micro-benchmarks report best-of, not median; headless `bench` has no warm-up and derives paint as a difference of medians.
- **B5 [P1]** Of the 13 scenarios in `UPGRADE.md` §11: 2 exist, 4 partial, 7 missing.

### 6.9 Docs and CI

#### A2 — README showcase claims dependencies the apps do not have [P2]
- **Where:** `README.md:194-201`.
- **Now:** claims Supabase, an LLM API, Axum, Reqwest (agent-manager), `git2`, Docker, Kubernetes (data-intel), SeaORM, `git2`, Reqwest (multitask-hub), a QR crate (vault-storage), ffmpeg/Rodio (nemo-design). The `Cargo.toml` files hold `rustx` only, plus `sysinfo` (ops-monitor) and `serde`/`socket2` (remote-files). `apps/multitask-hub/src/main.rs:4` says it has no such backend. The QR code is the npm `react-qrcode-logo`. README says 14 apps; there are 18.
- **Solution:** correct the table. **Risk:** none.

#### Doc items [P2–P3]
- `site/content/docs/javascript-libraries/compatibility.mdx`: its "Measured" table was measured on the webview engine, which no longer exists. It says so itself.
- `crates/rustx-cli/src/new.rs:271`: a comment says `npm install convex` needs nothing more. Convex needs WebSocket and `fetch` POST, which the engine lacks.
- `docs/superpowers/` (9 files) holds unrelated game design documents.
- API reference: `site/content/docs/reference/index.mdx` is a hand-written, non-exhaustive table. No crate sets `#![warn(missing_docs)]`. About 9 rustdoc usage examples in about 1 700 public items. `rustx-os` has 48% of public items documented (367 of 761) and is re-exported as `rustx::os::*`. Site `.mdx` examples are not compile-checked; README `rust` blocks are (`crates/rustx/tests/documented.rs`).
- `BUG.md` ends with a pasted prompt (the glass-notes report).

#### CI gaps [P1]
- No Linux or macOS `cargo test --workspace`; app scenario tests only on Windows.
- No benchmark or perf-regression job; no soak run.
- The `native` job uses `RUSTX_SOFTWARE=1`: `webgl`/`gpu` compile but never render.
- rustx-view `gpu` never built (V11).
- No `cargo clippy -p rustx-native --no-default-features -- -D warnings` (the `native-core` configuration has 9 warnings).
- macOS runners are reported "not acquired"; those jobs do not block.
- Gates count CSS warnings as clippy diagnostics (A1).

---

## 7. Optimisation opportunities, by expected effect

Ordered by evidence, not by ease. Gains are stated only where measured.

1. Bounded search in the compiler (C1): measured 3 s per transpile on the largest page at the audit; `d2a646f` reports 0.21 s after the change.
2. Linear state bookkeeping (R2): measured 43.6 ms at 1 000 rows, 1.31 s at 8 000.
3. One transpile per LSP change, off the read loop (L1): 17.4 s measured for one debug `didOpen`.
4. Remove the idle floors (R4, V8): not measured; expected to remove 10 (native) or about 60 (view) wakeups per second.
5. Shared rust-analyzer target dir (L6): about 0.9 GB per app measured.
6. Sub-root re-render (R3) and a typed op ABI (R9): structural, not measured; need owner validation.
7. Incremental restyle and layout in rustx-view (V4): 4.1 s measured for a 10 000-row layout.

## 8. What was verified

- Test suites run and passing: `rustx-compiler` (381 passed, 3 ignored, with the comment fix present), `rustx-lsp` 142, `rustx-cli` 134, `rustx-macro` 19, VS Code extension 81, `rustx-dom` + `rustx-runtime`, `rustx-app`, `rustx-view` 47 (+2 ignored), `rustx-ui` 17, `rustx-os` lib 231 (+1 ignored) and Linux integration files. `rustx-native`: all pass except the timing-sensitive audio test (R14).
- Reproduced by probe: R1, R2, R8, C2 (before the fix).
- Measured on a loaded machine: C1, L1, L6, R2, V4.
- Fixed on this branch since the audit: C2, list item order, window tint and corner radius, R1, the two mnemo compiler items above; C1 and R4 in part; R5.
- Not verified: anything on macOS; Windows-only paths (no Windows machine; CI only); rustx-view `gpu` build; WebGL and three.js rendering; R5, R6, R10, R11 behaviour (read from code).

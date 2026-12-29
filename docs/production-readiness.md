# Production readiness

Branch `upgrade/phase1-audit`, workspace version 0.7.2, December 2026.
An honest status per area, from the phase-1 audit
(`docs/architecture-audit.md`). "Verified" means a test, probe or run
showed it. "Read" means deduced from the code only.

## Verdict

rustx is **not production-ready** today for apps with large lists or
large pages, or for macOS users. It is usable for small and medium apps on Linux
and Windows with the native engine, with the known defects below.

## 1. Error handling

| Area | Status | Evidence |
|---|---|---|
| Compile errors | Good: `.rsx` coordinates, readable messages (non-UTF-8 files name the byte and the encoding). Only one error per compile (C3). | `error.rs`, `BUG.md` |
| Panics in app code | Caught at handlers, jobs, frame callbacks, remote writes, forget hooks. A caught panic during render leaves the page silently un-updated. | `frame.rs:203,219`, `state.rs:1020`, `mount.rs:276`, `panics.rs:16` |
| Panics in the engine | Not caught in `run_frame`, paint or `window_event`; the app exits without `shut_down` (R11). Read. | `rustx-native/src/host.rs:279-297,342-450` |
| JS errors | Reported (`console.error`, rejected promises) and caught by headless runs. A task over 10 s is interrupted. No JS memory limit. | `js.rs:203-212` |
| Async errors | Tasks are cancelled with their component; stale writes refused. Since `8bb86f0` a remote write wakes the engine instead of waiting for the 100 ms floor (R4). | `state.rs:1145-1160` |
| Missing resources | rustx-os refuses unsupported cases with a sentence. rustx-view panics without a display server (V9). Linux clipboard can block forever (O2). | `rustx-view/src/lib.rs:1770,1787-1789`; `linux/clipboard.rs:106-120` |
| Logging | `eprintln!` throughout; no structured logging to route or silence. | audit §4 |

## 2. Memory safety

| Crate | `unsafe` | Notes |
|---|---|---|
| `rustx-dom`, `rustx-runtime`, `rustx` facade | 0 | — |
| `rustx-ui` | 0 | no `unwrap`/`expect` outside tests |
| `rustx-view` | 1 (`headless.rs:547`, `set_var` at start-up) | 18 `expect(` calls |
| `rustx-native` | listed, not totalled | `js.rs` `DOC` raw pointer (sound only without re-entry; not enforced); raw QuickJS calls (correct memory handling; input now checked since `e193535`); `render.rs:162` slice view (sound); `mallopt`/`malloc_trim`; about 40 blocks in `webgl.rs` and some in `audio.rs`, feature-gated and not reviewed line by line |
| `rustx-os` | 349 occurrences, 313 blocks; 224 `SAFETY` comments | `from_raw_parts` bounded by API lengths; macOS `Box` round-trips balanced; no `clippy::undocumented_unsafe_blocks` |
| `rustx-compiler`, `rustx-lsp`, `rustx-cli`, `rustx-macros` | not counted | — |

Other memory-safety relevant items:

- `RefCell` re-entrancy panics in `cell`, `keep_at`, `State::update` (R8). Verified.
- The QuickJS bytecode cache fed unchecked files to `JS_ReadObject` (R5). Fixed in `e193535`: mark, length and FNV-1a checksum checked before reading; atomic writes.
- Process-wide panic hook swapped during GPU start in both engines (V7). Read.

## 3. Stability and leaks

| Item | Status |
|---|---|
| Keyed-row state leak and resurrection (R1) | **Verified** by probe; **fixed** in `136cc4d` with a test. |
| Quadratic state bookkeeping (R2) | **Verified**: 43.6 ms at 1 000 rows, 1.31 s at 8 000 (release probe, loaded machine). |
| rustx-view rich-editor state in reused slots (V2) | Read. |
| rustx-view image cache unbounded (V3) | Read. |
| Editor undo holds 500 document copies (V5) | Read; 500 MB for a 1 MB document is computed, not measured. |
| `Remote` mailbox unbounded between frames | Read. |
| LSP: rust-analyzer notifications pile up in an unbounded channel (L3) | Read. |
| Linux clipboard zombie on write error (O2) | Read. |
| Tray lost on panel restart (O3) | Read. |
| Windows subclass list never purged (O6) | Read. |
| Window close | `shut_down` unmounts roots before the async runtime stops. A programmatic close calls `process::exit(0)` without saving placement. rustx-view exits with `process::exit(0)` after the loop. |
| Soak (30 min) | **Never run.** No long-run memory or CPU test exists. |
| Deadlocks, races | None found. Single UI thread; workers write through mailboxes. Not stress-tested. |

## 4. Tests and CI

### Run during the audit (Linux X11, debug unless stated, loaded machine)

| Suite | Result |
|---|---|
| `rustx-compiler` | 381 passed, 0 failed, 3 ignored (with the comment fix present, then uncommitted) |
| `rustx-lsp` | 142 passed |
| `rustx-cli` | 134 passed |
| `rustx-macro` | 19 passed |
| VS Code extension | 81 passed |
| `rustx-dom`, `rustx-runtime` | all passed |
| `rustx-app` (facade, `native-core`) | all passed |
| `rustx-native` (defaults `js`, `webgl`, `audio`) | all passed except `a_realtime_context_runs_its_clock` (10 s deadline; 9.40 s alone; failed twice in the full run) |
| `cargo check -p rustx-native --no-default-features` | passed, 9 dead-code warnings |
| `rustx-view`, `rustx-ui`, `rustx-os` | passed (view 47 + 2 ignored; ui 17; os lib 231 + 1 ignored; Linux integration files) |
| `cargo check --workspace --exclude video-editor` | passed, 9 min 00 s |
| Headless: zoo, hybrid, agent-manager | ok; other apps failed for environment reasons (disk full) and were not retried |

### Coverage gaps

- 12 of 13 app headless scripts are `monkey 200` with no assertion; 5 apps have none, including the three.js app and the transparent-window app.
- App scenario tests (8 apps) run only on Windows.
- No Linux or macOS `cargo test --workspace`.
- rustx-view `gpu` never built in CI. GPU and WebGL paths never render in CI.
- No performance or regression benchmark job. No soak.
- No clippy run on the `native-core` configuration of `rustx-native`.
- Site `.mdx` examples are not compile-checked.

### CI state

The latest `main` run (2026-12-26) failed in `gates (windows)`: `fmt` and
one real clippy error, both in `apps/glass-notes/src/main.rs`. The gate
reported "116 diagnostic(s)" because it counts rustx-view CSS warnings (A1).
Build, 1510 tests and docs passed in that run. Earlier failures (2026-12-24)
were not inspected.

## 5. Multi-platform

| Platform | Status |
|---|---|
| Linux X11 | Primary development platform; most features verified. Several services depend on external programs (`xclip`, `zenity`, `notify-send`, `curl`). |
| Linux Wayland | Window, transparency and blur through winit/softbuffer; screenshots refuse; window control by handle refuses without XWayland; global shortcuts need the `shortcut-portal` feature. Not exercised in the audit. |
| Windows | Broadest native implementation (Win32). Verified by CI gates only; no Windows machine in the audit. |
| macOS | 18 of 26 platform files have never been compiled for or run on a Mac. CI macOS runners are reported "not acquired" and do not block. **Treat as unsupported until run on a Mac.** |

Detail per feature: `docs/compatibility-matrix.md`.

## 6. Blockers before calling rustx "production"

In order:

1. **R2** quadratic state bookkeeping.
2. **L1** LSP double transpile on the read loop; the rest of **C1** (signatures once, a perf guard).
3. **R4** idle wakeups (the 100 ms floor; the wake on remote writes is done); **V8** for the view engine.
4. **R11** catch engine panics and shut down cleanly.

Closed on this branch: R1 (`136cc4d`), R5 (`e193535`), most of C1 (`d2a646f`).
7. CI: Linux `cargo test --workspace`, app scenario tests on Linux, assertions in headless scripts, `native-core` clippy, rustx-view `gpu` build.
8. A reproducible benchmark suite with raw data (`docs/benchmark-methodology.md`), including a 30-minute soak.
9. macOS: run the platform layer on a Mac, or document macOS as unsupported.
10. Docs that match the code: README showcase (A2), compatibility page re-measured on the native engine, stale platform headers (O4).

## 7. Verified vs not verified

**Verified in the audit:** the test results above; R1, R2, R8 and C2 by
probe; C1, L1, L6, V4 timings on a loaded machine; native-core vs native
dependency counts; QuickJS absent from `native-core` and lazily started in
`native`; npm library behaviour for React 18, Lucide, Recharts, shadcn
Dialog and Tabs in headless runs; the CI failure cause.

**Fixed on this branch since the audit:** C2 (`aff1eb0`), list item order
(`b55d314`), window tint and corner radius (`60f937b`), R1 (`136cc4d`),
mnemo `HashMap::get` and match-guard reads (`2a29cda`), most of C1
(`d2a646f`), R5 (`e193535`), the wake half of R4 (`8bb86f0`). Each commit
adds tests except `d2a646f`, whose evidence is byte-identical output.
Not yet re-run in CI; no number from those commit messages was re-measured
for this document.

**Not verified:** anything on macOS; Windows-only code outside CI; Wayland
specifics; rustx-view `gpu` build; WebGL and three.js rendering; React 19;
Tiptap in a real window (IME, bidi); idle CPU and wakeup counts; R5, R6,
R10, R11 behaviour at run time; GPU memory of any configuration.
